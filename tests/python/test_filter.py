import junkfilter
import pytest

RULES = """
[[rules]]
name = "tiny"
when = ["words < 3"]

[[rules]]
name = "file-index"
when = ["phrase_index_of >= 1"]
"""

PROSE = "The committee met on Tuesday to review the budget.\nIt approved two proposals."
INDEX = "Index of /pub\n../\nreadme.txt\ndata.csv"


def test_check_and_explain_a_batch():
    flt = junkfilter.Filter(RULES)
    assert flt.rules == ["tiny", "file-index"]
    assert flt.check([PROSE, INDEX, "hi"]) == [False, True, True]
    assert flt.explain([PROSE, INDEX, "hi"]) == [[], ["file-index"], ["tiny"]]


def test_accepts_any_iterable_of_str():
    flt = junkfilter.Filter(RULES)
    assert flt.check(text for text in [PROSE, INDEX]) == [False, True]
    assert flt.check([]) == []


def test_rejects_a_single_str_and_non_str_items():
    flt = junkfilter.Filter(RULES)
    with pytest.raises(TypeError, match="single str"):
        flt.check(PROSE)
    with pytest.raises(TypeError, match="expected str, got int"):
        flt.check([PROSE, 3])


def test_reports_invalid_rules():
    with pytest.raises(ValueError, match="unknown signal `wordz`"):
        junkfilter.Filter('[[rules]]\nname = "a"\nwhen = ["wordz < 3"]')


def test_measure_returns_one_column_per_signal():
    columns = junkfilter.measure([PROSE, INDEX])
    assert list(columns) == junkfilter.signal_names()
    assert list(columns["lines"]) == [2.0, 4.0]
    assert columns["phrase_index_of"][1] == 1.0


def test_surrogates_are_read_as_replacement_characters():
    columns = junkfilter.measure(["a\udcff b"])
    assert columns["replacement_share"][0] > 0


def test_default_filter_uses_the_default_rules():
    domains = "\n".join(f"WWW.{i}AB.COM" for i in range(200))
    prose = (
        "The committee met on Tuesday to review the budget for the coming year. After a long "
        "discussion it approved two proposals, one for the library and one for the school."
    )
    flt = junkfilter.Filter()
    assert flt.rules == junkfilter.Filter(junkfilter.DEFAULT_RULES).rules
    assert flt.explain([domains, prose])[0][0] == "web-address-lines"
    assert flt.check([domains, prose]) == [True, False]
