from array import array
from collections.abc import Iterable

__version__: str
DEFAULT_RULES: str
"""The default rule set in TOML, tuned for high precision."""

class Filter:
    """A junk filter built from a TOML rule set.

    A rule has a name and conditions on signals, all of which must hold
    for it to fire; a document is junk when any rule fires. Without
    rules, the filter uses `DEFAULT_RULES`.
    """

    def __init__(self, rules: str = ...) -> None: ...
    @property
    def rules(self) -> list[str]:
        """The names of the enabled rules, in evaluation order."""
    def check(self, texts: Iterable[str]) -> list[bool]:
        """Whether each document is junk."""
    def explain(self, texts: Iterable[str]) -> list[list[str]]:
        """The names of every rule that fires for each document."""

def measure(texts: Iterable[str]) -> dict[str, array[float]]:
    """Every signal of each document: signal name to one double per document."""

def signal_names() -> list[str]:
    """The names of every signal, in a fixed order."""
