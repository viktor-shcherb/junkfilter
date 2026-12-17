from importlib.metadata import version

import junkfilter


def test_version_is_the_package_version():
    assert junkfilter.__version__ == version("junkfilter")
    assert "-" not in junkfilter.__version__
