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


def test_measure_counts_boilerplate_lines_at_or_above_the_site_share():
    page = "Skip to content\nAbstract\nThe survey ran from May to July."
    every = junkfilter.measure([page])["boilerplate_line_share"][0]
    common = junkfilter.measure([page], min_site_share=0.001)["boilerplate_line_share"][0]
    assert every > common > 0
    assert junkfilter.measure([page], min_site_share=1.0)["boilerplate_line_share"][0] == 0
    with pytest.raises(ValueError, match="min_site_share"):
        junkfilter.measure([page], min_site_share=2.0)


def test_surrogates_are_read_as_replacement_characters():
    columns = junkfilter.measure(["a\udcff b"])
    assert columns["replacement_share"][0] > 0


def test_default_filter_uses_the_default_config():
    domains = "\n".join(f"WWW.{i}AB.COM" for i in range(200))
    prose = (
        "The committee met on Tuesday to review the budget for the coming year. After a long "
        "discussion it approved two proposals, one for the library and one for the school."
    )
    flt = junkfilter.Filter()
    assert flt.family == "web"
    assert junkfilter.Filter(family="pdf").family == "pdf"
    assert flt.explain([domains, prose]) == [["model"], []]
    assert flt.check([domains, prose]) == [True, False]


MODEL = """
[model]
signals = ["letters", "dup_50char_share"]
baseline = -2.0
family = "web"
thresholds = { web = 0.5, pdf = 0.95 }

[[model.trees]]
signal = [1, -1, -1]
split = [0.5, 0.0, 0.0]
left = [1, 0, 0]
right = [2, 0, 0]
value = [0.0, 0.0, 3.0]
"""

REPEATED = "buy cheap shoes online now " * 20


def test_model_scores_and_decides_by_family():
    flt = junkfilter.Filter(RULES + MODEL)
    assert flt.family == "web"
    scores = flt.score([PROSE, REPEATED])
    assert scores[0] < 0.5 <= scores[1]
    assert flt.leaves([PROSE, REPEATED]) == [[1], [2]]
    assert flt.explain([PROSE, INDEX, REPEATED]) == [[], ["file-index"], ["model"]]
    pdf = junkfilter.Filter(RULES + MODEL, family="pdf")
    assert pdf.family == "pdf"
    assert pdf.check([REPEATED]) == [False]


def test_model_errors():
    with pytest.raises(ValueError, match="no threshold for family `news`"):
        junkfilter.Filter(MODEL, family="news")
    with pytest.raises(ValueError, match="no model"):
        junkfilter.Filter(RULES).score([PROSE])
    with pytest.raises(ValueError, match="reserved"):
        junkfilter.Filter(MODEL + '[[rules]]\nname = "model"\nwhen = ["words < 3"]')
