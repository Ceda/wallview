"""Filler word texts and question rules, one entry per language."""

from dataclasses import dataclass
from typing import Final

POOL_ANY: Final = "any"
POOL_QUESTION: Final = "question"


@dataclass(frozen=True)
class FillerLanguage:
    """The filler words of a language and the words that make a request a question.

    A request is a question when its first word is in `whole`, or its first
    word is in `first` and its second in `second`.
    """

    neutral: tuple[str, ...]
    question: tuple[str, ...]
    first: tuple[str, ...]
    second: tuple[str, ...]
    whole: tuple[str, ...] = ()

    @property
    def texts(self) -> tuple[tuple[str, str], ...]:
        """Return every text with its pool."""
        return (
            *((text, POOL_ANY) for text in self.neutral),
            *((text, POOL_QUESTION) for text in self.question),
        )

    @property
    def rule(self) -> dict[str, list[str]]:
        """Return the question rule as the panel takes it."""
        return {
            "first": list(self.first),
            "second": list(self.second),
            "whole": list(self.whole),
        }


LANGUAGES: Final[dict[str, FillerLanguage]] = {
    "cs": FillerLanguage(
        neutral=(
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
        ),
        question=("Podívám se.", "Mrknu na to.", "Zjistím to."),
        first=(
            "kdo",
            "kdy",
            "kolik",
            "jaký",
            "jaká",
            "jaké",
            "jakého",
            "jakou",
            "jakém",
            "jakým",
            "jací",
            "jakých",
            "jakými",
        ),
        second=(
            "je",
            "jsou",
            "bude",
            "budou",
            "byl",
            "byla",
            "bylo",
            "byli",
            "byly",
        ),
    ),
    "en": FillerLanguage(
        neutral=(
            "One moment.",
            "Just a moment.",
            "One second.",
            "Just a sec.",
            "Hold on.",
            "Hang on.",
            "Give me a second.",
            "A moment, please.",
            "Right away.",
        ),
        question=("Let me check.", "Let me look.", "Let me find out."),
        first=("who", "what", "when", "where", "which", "how"),
        second=("is", "are", "was", "were", "will"),
        whole=("what's", "who's", "when's", "where's", "how's"),
    ),
}


def primary_subtag(language: str | None) -> str:
    """Return the primary subtag of a language code, in lowercase."""
    return (language or "").replace("_", "-").split("-")[0].lower()
