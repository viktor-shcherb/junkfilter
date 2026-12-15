"""junkfilter removes junk documents from text extracted from web pages.

Every call takes a batch of documents and processes it with the GIL
released::

    import junkfilter

    flt = junkfilter.Filter('''
        [[rules]]
        name = "file-index"
        when = ["phrase_index_of >= 1"]
    ''')
    flt.check(texts)    # [True, False, ...]
    flt.explain(texts)  # [["file-index"], [], ...]
    junkfilter.measure(texts)["words"]  # array('d', [...])
"""

from junkfilter._junkfilter import Filter, __version__, measure, signal_names

__all__ = ["Filter", "__version__", "measure", "signal_names"]
