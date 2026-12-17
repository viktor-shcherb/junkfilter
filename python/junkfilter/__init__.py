"""junkfilter removes junk documents from text extracted from web pages.

Every call takes a batch of documents and processes it with the GIL
released::

    import junkfilter

    junkfilter.Filter().check(texts)  # the default model

    flt = junkfilter.Filter('''
        [[rules]]
        name = "file-index"
        when = ["phrase_index_of >= 1"]
    ''')
    flt.check(texts)    # [True, False, ...]
    flt.explain(texts)  # [["file-index"], [], ...]
    junkfilter.measure(texts)["words"]  # array('d', [...])
"""

from importlib.metadata import version

from junkfilter._junkfilter import DEFAULT_CONFIG, Filter, measure, signal_names

__version__ = version("junkfilter")

__all__ = ["DEFAULT_CONFIG", "Filter", "__version__", "measure", "signal_names"]
