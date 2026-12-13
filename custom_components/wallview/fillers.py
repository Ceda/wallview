"""Filler word texts, one universal list per language, and the expressive tag."""

from collections.abc import Mapping
from typing import Any, Final

EXPRESSIVE_TAG: Final = "[thoughtful]"
TAG_MODELS: Final[dict[str, frozenset[str]]] = {
    "elevenlabs": frozenset({"eleven_v3", "eleven_v4", "eleven_v4_turbo"}),
}

LANGUAGES: Final[dict[str, tuple[str, ...]]] = {
    "cs": (
        "Moment.",
        "Momentík.",
        "Chvilku.",
        "Chviličku.",
        "Chvilinku.",
        "Vteřinku.",
        "Sekundu.",
        "Počkej.",
        "Okamžik.",
        "Malý moment.",
        "Hned.",
        "Podívám se na to.",
    ),
    "en": (
        "One moment.",
        "Just a moment.",
        "One second.",
        "Just a sec.",
        "Hold on.",
        "Hang on.",
        "Give me a second.",
        "A moment, please.",
        "Right away.",
        "On it.",
    ),
}


def primary_subtag(language: str | None) -> str:
    """Return the primary subtag of a language code, in lowercase."""
    return (language or "").replace("_", "-").split("-")[0].lower()


def audio_tag(platform: str | None, options: Mapping[str, Any]) -> str:
    """Return the tag that makes a phrase sound thoughtful.

    "" where the tag would be read aloud.
    """
    model = options.get("model")
    if isinstance(model, str) and model in TAG_MODELS.get(platform or "", frozenset()):
        return EXPRESSIVE_TAG
    return ""


def spoken(text: str, tag: str) -> str:
    """Return the message sent to the engine."""
    return f"{tag} {text}" if tag else text
