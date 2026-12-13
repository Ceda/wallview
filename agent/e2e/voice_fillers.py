import asyncio
import base64
import glob
import json
import math
import os
import struct
import sys

from aioesphomeapi import APIClient, SupportsResponseType, VoiceAssistantEventType as E

STUBS = os.environ["STUBS"]
RECORDS = "/run/wallview/voice-test"
KEY_FILE = "/data/wallview/api.key"
RATE = 16000
WINDOW = 320
FILLER_TONE = 700
ANSWER_TONE = 500
FIRST_KEY = "0123456789abcdef"
OTHER_KEY = "fedcba9876543210"
RULE = {"first": ["who", "what", "when", "where", "which", "how"], "second": ["is", "are", "was", "were", "will"], "whole": ["what's"]}
ANY = ["Moment.", "One second.", "Hold on."]
QUESTION = "Let me check."
FILLERS = [(text, "any", 0.5) for text in ANY] + [(QUESTION, "question", 1.0)]
LOCAL = 0.03
SLOW = 1.3

failed = []


def check(name, condition):
    print(("ok   " if condition else "FAIL ") + name, flush=True)
    if not condition:
        failed.append(name)


def tone(frequency, seconds, amplitude=12000):
    return b"".join(struct.pack("<h", int(amplitude * math.sin(2 * math.pi * frequency * n / RATE))) for n in range(int(RATE * seconds)))


def windows_of_tone(data, frequency):
    samples = struct.unpack(f"<{len(data) // 2}h", data[: len(data) // 2 * 2])
    step = 2 * math.pi * frequency / RATE
    found = 0
    for start in range(0, len(samples) - WINDOW + 1, WINDOW):
        window = samples[start : start + WINDOW]
        energy = sum(value * value for value in window)
        if energy < WINDOW * 3000 * 3000:
            continue
        real = sum(value * math.cos(step * n) for n, value in enumerate(window))
        imaginary = sum(value * math.sin(step * n) for n, value in enumerate(window))
        found += 2 * (real * real + imaginary * imaginary) / WINDOW / energy > 0.9
    return found


class Panel:
    def __init__(self):
        psk = None
        if os.path.exists(KEY_FILE):
            with open(KEY_FILE) as file:
                psk = file.read().strip()
        self.api = APIClient("127.0.0.1", 6053, None, noise_psk=psk)
        self.starts = asyncio.Queue()
        self.chunks = 0
        self.actions = []

    async def connect(self):
        await self.api.connect(login=True)
        entities, services = await self.api.list_entities_services()
        self.entities = {entity.object_id: entity for entity in entities}
        self.services = {service.name: service for service in services}
        self.api.subscribe_home_assistant_states_and_services(lambda state: None, self.actions.append, lambda entity, attribute: None)
        self.api.subscribe_voice_assistant(handle_start=self.started, handle_stop=self.stopped, handle_audio=self.heard)
        await asyncio.sleep(0.5)

    async def started(self, conversation_id, flags, audio_settings, wake_word_phrase):
        await self.starts.put(flags)
        return 0

    async def stopped(self, abort):
        pass

    async def heard(self, data, data2=None):
        self.chunks += 1

    async def call(self, name, data):
        response = await self.api.execute_service(self.services[name], data, return_response=name == "voice_fillers_use", timeout=10)
        return response

    async def use(self, key):
        response = await self.call("voice_fillers_use", {"key": key, "key_2": key, "questions": True, "wake_word": "Okay Nabu", "wake_word_2": ""})
        return json.loads(response.response_data) if response.success else None

    async def push(self, key):
        results = []
        for index, (text, pool, seconds) in enumerate(FILLERS):
            audio = base64.b64encode(tone(FILLER_TONE, seconds)).decode()
            results.append((await self.call("voice_fillers_put", {"key": key, "index": index, "count": len(FILLERS), "pool": pool, "text": text, "audio": audio})).success)
        results.append((await self.call("voice_fillers_commit", {"key": key, "count": len(FILLERS), "language": "en", "rule": json.dumps(RULE)})).success)
        return all(results)

    async def run(self, answer_after, request="Turn on the light", continued=False, follow_up=False):
        records = set(glob.glob(f"{RECORDS}/*.json"))
        played = set(glob.glob(f"{STUBS}/played/*.raw"))
        if not follow_up:
            self.api.button_command(self.entities["listen"].key)
        flags = await asyncio.wait_for(self.starts.get(), 10)
        event = self.api.send_voice_assistant_event
        event(E.VOICE_ASSISTANT_RUN_START, {})
        event(E.VOICE_ASSISTANT_STT_START, {})
        heard = self.chunks
        for _ in range(100):
            if self.chunks >= heard + 5:
                break
            await asyncio.sleep(0.05)
        event(E.VOICE_ASSISTANT_STT_VAD_START, {})
        await asyncio.sleep(0.3)
        event(E.VOICE_ASSISTANT_STT_VAD_END, {})
        await asyncio.sleep(0.05)
        event(E.VOICE_ASSISTANT_STT_END, {"text": request})
        await asyncio.sleep(answer_after)
        event(E.VOICE_ASSISTANT_INTENT_END, {"conversation_id": "c1", "continue_conversation": "1" if continued else "0"})
        event(E.VOICE_ASSISTANT_TTS_START, {"text": "ok"})
        event(E.VOICE_ASSISTANT_TTS_STREAM_START, {})
        event(E.VOICE_ASSISTANT_TTS_END, {"url": "http://ha/x.wav"})
        event(E.VOICE_ASSISTANT_RUN_END, {})
        answer = tone(ANSWER_TONE, 0.6)
        for start in range(0, len(answer), 1024):
            self.api.send_voice_assistant_audio(answer[start : start + 1024])
            await asyncio.sleep(0.02)
        event(E.VOICE_ASSISTANT_TTS_STREAM_END, {})
        for _ in range(200):
            if set(glob.glob(f"{RECORDS}/*.json")) - records:
                break
            await asyncio.sleep(0.05)
        await asyncio.sleep(0.3)
        new = sorted(set(glob.glob(f"{RECORDS}/*.json")) - records)
        record = {}
        if new:
            with open(new[0]) as file:
                record = json.load(file)
        sound = b""
        for path in sorted(set(glob.glob(f"{STUBS}/played/*.raw")) - played):
            with open(path, "rb") as file:
                sound += file.read()
        return flags, record, windows_of_tone(sound, FILLER_TONE), windows_of_tone(sound, ANSWER_TONE)


def outcome(record):
    prelude = record.get("prelude") or {}
    return prelude.get("filler"), prelude.get("filler_skip")


async def pushed(panel):
    switch = panel.entities.get("filler_words")
    check("the Filler words switch is listed", switch is not None and switch.name == "Filler words")
    shapes = {name: (service.supports_response, [argument.name for argument in service.args]) for name, service in panel.services.items() if name.startswith("voice_fillers_")}
    check(
        "the three actions are listed with their arguments",
        shapes
        == {
            "voice_fillers_use": (SupportsResponseType.ONLY, ["key", "key_2", "questions", "wake_word", "wake_word_2"]),
            "voice_fillers_put": (SupportsResponseType.STATUS, ["key", "index", "count", "pool", "text", "audio"]),
            "voice_fillers_commit": (SupportsResponseType.STATUS, ["key", "count", "language", "rule"]),
        },
    )
    wanted = [action for action in panel.actions if action.service == "esphome.wallview_voice_fillers_wanted"]
    check("the panel asks for filler words once", len(wanted) == 1 and wanted[0].is_event)

    answer = await panel.use(FIRST_KEY)
    check("no set is held at first", answer == {"protocol": 1, "held": [], "active": "", "max_files": 24, "min_file_bytes": 6400, "max_file_bytes": 32000, "max_set_bytes": 524288})
    _, record, filler, answered = await panel.run(SLOW)
    check("without a set only the thinking sound plays", outcome(record) == (None, "no_set") and filler == 0 and answered > 10)

    check("a set is pushed", await panel.push(FIRST_KEY))
    answer = await panel.use(FIRST_KEY)
    check("the pushed set is held and active", answer["held"] == [FIRST_KEY] and answer["active"] == FIRST_KEY)

    _, record, filler, answered = await panel.run(SLOW)
    text, _ = outcome(record)
    check("a slow answer gets a filler for a command", text in ANY and record["prelude"]["filler_key"] == FIRST_KEY and record["prelude"]["filler_cut"] is False)
    check("the filler is heard and the answer after it", filler >= 15 and answered > 10)
    timing = record["timing_ms"]
    check("the filler starts 400 ms after speech to text", 350 <= timing["filler"] - timing["stt_end"] <= 700)

    _, record, filler, _ = await panel.run(LOCAL)
    check("a local answer gets no filler", outcome(record) == (None, "blocked") and filler == 0 and "filler" not in record["timing_ms"])

    _, record, filler, answered = await panel.run(0.6, request="What is the time")
    text, _ = outcome(record)
    check("the answer cuts a filler it overtakes", text in ANY + [QUESTION] and record["prelude"]["filler_cut"] is True and answered > 10)

    _, record, _, _ = await panel.run(SLOW, continued=True)
    check("a run that asks back gets a filler", outcome(record)[0] in ANY)
    flags, record, filler, _ = await panel.run(SLOW, follow_up=True)
    check("the follow-up run after it gets none", flags == 0 and record.get("mode") == "continue" and outcome(record) == (None, "blocked") and filler == 0)

    panel.api.switch_command(panel.entities["filler_words"].key, False)
    await asyncio.sleep(0.3)
    _, record, filler, _ = await panel.run(SLOW)
    check("switched off, no filler plays", outcome(record) == (None, "off") and filler == 0)
    _, record, filler, _ = await panel.run(LOCAL)
    check("switched off, a local answer reports the same", outcome(record) == (None, "off") and filler == 0)
    panel.api.switch_command(panel.entities["filler_words"].key, True)
    await asyncio.sleep(0.3)

    await panel.use(OTHER_KEY)
    _, record, filler, _ = await panel.run(SLOW)
    check("another voice gets no filler", outcome(record) == (None, "no_set") and filler == 0)


async def restarted(panel):
    _, record, filler, _ = await panel.run(SLOW)
    check("after a restart no filler plays until the key is sent", outcome(record) == (None, "no_set") and filler == 0)
    answer = await panel.use(FIRST_KEY)
    check("the set survived the restart", answer["held"] == [FIRST_KEY] and answer["active"] == FIRST_KEY)
    _, record, filler, _ = await panel.run(SLOW)
    check("and plays again", outcome(record)[0] in ANY and filler >= 15)


async def unkeyed(panel):
    audio = base64.b64encode(tone(FILLER_TONE, 0.5)).decode()
    calls = {
        "voice_fillers_use": {"key": FIRST_KEY, "key_2": FIRST_KEY, "questions": True, "wake_word": "", "wake_word_2": ""},
        "voice_fillers_put": {"key": OTHER_KEY, "index": 0, "count": 1, "pool": "any", "text": ANY[0], "audio": audio},
        "voice_fillers_commit": {"key": OTHER_KEY, "count": 1, "language": "en", "rule": json.dumps(RULE)},
    }
    responses = [await panel.call(name, data) for name, data in calls.items()]
    check("without the panel's API key every action is refused", all(not response.success and "API key" in response.error_message for response in responses))
    _, record, filler, _ = await panel.run(SLOW)
    check("and no filler plays", outcome(record) == (None, "no_set") and filler == 0)


async def main():
    panel = Panel()
    await panel.connect()
    await {"pushed": pushed, "restarted": restarted, "unkeyed": unkeyed}[sys.argv[1]](panel)
    await panel.api.disconnect()
    print(f"{len(failed)} failed")
    sys.exit(1 if failed else 0)


asyncio.run(main())
