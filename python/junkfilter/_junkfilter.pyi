from array import array
from collections.abc import Iterable

DEFAULT_CONFIG: str
"""The default configuration in TOML: a model with thresholds for the web, pdf and math families."""

class Filter:
    """A junk filter built from a TOML configuration of rules and a model.

    A rule has a name and conditions on signals, all of which must hold
    for it to fire. A model is a set of boosted trees whose score is
    compared with the threshold of a source family. A document is junk
    when any rule fires or the score reaches the threshold. Without a
    configuration, the filter uses `DEFAULT_CONFIG`; without a family, the
    model's default family.
    """

    def __init__(self, config: str = ..., family: str | None = None) -> None: ...
    @property
    def rules(self) -> list[str]:
        """The names of the enabled rules, in evaluation order."""
    @property
    def family(self) -> str | None:
        """The source family whose model threshold decides, or None without a model."""
    def check(self, texts: Iterable[str]) -> list[bool]:
        """Whether each document is junk."""
    def explain(self, texts: Iterable[str]) -> list[list[str]]:
        """The names of every rule that fires for each document, then `model` if the model fires."""
    def score(self, texts: Iterable[str]) -> list[float]:
        """The model's score of each document."""
    def leaves(self, texts: Iterable[str]) -> list[list[int]]:
        """The leaf, within its tree, that each tree of the model reaches for each document."""

def measure(texts: Iterable[str], min_site_share: float = 0.0) -> dict[str, array[float]]:
    """Every signal of each document: signal name to one double per document.

    Boilerplate signals count the table lines found on at least
    `min_site_share` of the sites of the table's sample.
    """

def signal_names() -> list[str]:
    """The names of every signal, in a fixed order."""
