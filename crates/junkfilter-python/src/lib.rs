//! The Python binding of the junkfilter engine: the `junkfilter._junkfilter`
//! extension module that the `junkfilter` package re-exports.

use pyo3::prelude::*;

#[pymodule(name = "_junkfilter")]
fn init(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add("__version__", junkfilter::VERSION)?;
    Ok(())
}
