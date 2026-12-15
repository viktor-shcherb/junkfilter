//! The Python binding of the junkfilter engine: the `junkfilter._junkfilter`
//! extension module that the `junkfilter` package re-exports.
//!
//! Every call takes a batch of documents. It reads the documents in place
//! from their `str` objects, releases the GIL, processes them one after
//! another on the calling thread with the thread's workspace, retakes the
//! GIL and builds the results. Batches amortise the cost of crossing into
//! Python; the binding spawns no threads, so callers parallelise by
//! running batches on several threads or processes.

use std::borrow::Cow;
use std::cell::RefCell;

use junkfilter::{Filter as Engine, Measurer, Signal, Workspace};
use pyo3::exceptions::{PyTypeError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::{PyBytes, PyDict, PyList, PyString};

thread_local! {
    /// The workspace of the calls on this thread. A call holds it only
    /// while the GIL is released, so no Python code runs while it is held.
    static WORKSPACE: RefCell<Workspace> = RefCell::new(Workspace::new());
}

/// The `str` objects of a batch.
fn strings_of<'py>(texts: &Bound<'py, PyAny>) -> PyResult<Vec<Bound<'py, PyString>>> {
    if texts.is_instance_of::<PyString>() {
        return Err(PyErr::new::<PyTypeError, _>(
            "expected an iterable of str, got a single str",
        ));
    }
    texts
        .try_iter()?
        .map(|item| {
            let item = item?;
            let kind = item.get_type().name()?.to_string();
            item.cast_into::<PyString>()
                .map_err(|_| PyErr::new::<PyTypeError, _>(format!("expected str, got {kind}")))
        })
        .collect()
}

/// Runs `each` on every text with the thread's workspace, without the
/// GIL. The texts are read in place: a `str` is immutable and the
/// caller's references keep it alive. A `str` holding surrogate code
/// points, which UTF-8 cannot hold, is copied with U+FFFD in their place.
fn run<T: Send>(
    py: Python<'_>,
    strings: &[Bound<'_, PyString>],
    each: impl Fn(&str, &mut Workspace) -> T + Sync,
) -> Vec<T> {
    let texts: Vec<Cow<'_, str>> = strings
        .iter()
        .map(|string| string.to_string_lossy())
        .collect();
    py.detach(|| {
        WORKSPACE
            .with_borrow_mut(|workspace| texts.iter().map(|text| each(text, workspace)).collect())
    })
}

/// A junk filter built from a TOML rule set, by default `DEFAULT_RULES`.
#[pyclass(frozen, module = "junkfilter")]
struct Filter {
    engine: Engine,
}

#[pymethods]
impl Filter {
    #[new]
    #[pyo3(signature = (rules = junkfilter::DEFAULT_RULES))]
    fn new(rules: &str) -> PyResult<Filter> {
        Engine::new(rules)
            .map(|engine| Filter { engine })
            .map_err(|error| PyErr::new::<PyValueError, _>(error.to_string()))
    }

    /// The names of the enabled rules, in evaluation order.
    #[getter]
    fn rules(&self) -> Vec<String> {
        self.engine
            .rules()
            .iter()
            .map(|rule| rule.name.clone())
            .collect()
    }

    /// Whether each document is junk.
    fn check<'py>(&self, texts: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyList>> {
        let py = texts.py();
        let strings = strings_of(texts)?;
        let decisions = run(py, &strings, |text, workspace| {
            self.engine.check(text, workspace)
        });
        PyList::new(py, decisions)
    }

    /// The names of every rule that fires for each document.
    fn explain<'py>(&self, texts: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyList>> {
        let py = texts.py();
        let strings = strings_of(texts)?;
        let fired = run(py, &strings, |text, workspace| {
            self.engine.explain(text, workspace)
        });
        let names: Vec<Bound<'py, PyString>> = self
            .engine
            .rules()
            .iter()
            .map(|rule| PyString::new(py, &rule.name))
            .collect();
        let lists = fired
            .iter()
            .map(|indexes| PyList::new(py, indexes.iter().filter_map(|&index| names.get(index))))
            .collect::<PyResult<Vec<_>>>()?;
        PyList::new(py, lists)
    }
}

/// Every signal of each document, as a dict from signal name to an
/// `array.array` of doubles with one value per document.
#[pyfunction]
fn measure<'py>(texts: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyDict>> {
    let py = texts.py();
    let strings = strings_of(texts)?;
    let measurer = Measurer::new();
    let rows = run(py, &strings, |text, workspace| {
        measurer.measure(text, workspace)
    });
    let columns: Vec<Vec<u8>> = py.detach(|| {
        Signal::ALL
            .iter()
            .map(|&signal| {
                rows.iter()
                    .flat_map(|signals| signals.get(signal).to_ne_bytes())
                    .collect()
            })
            .collect()
    });
    let array = py.import("array")?.getattr("array")?;
    let result = PyDict::new(py);
    for (&signal, column) in Signal::ALL.iter().zip(columns) {
        let values = array.call1(("d",))?;
        values.call_method1("frombytes", (PyBytes::new(py, &column),))?;
        result.set_item(signal.name(), values)?;
    }
    Ok(result)
}

/// The names of every signal, in a fixed order.
#[pyfunction]
fn signal_names() -> Vec<&'static str> {
    Signal::ALL.iter().map(|signal| signal.name()).collect()
}

#[pymodule(name = "_junkfilter")]
fn init(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add("__version__", junkfilter::VERSION)?;
    module.add("DEFAULT_RULES", junkfilter::DEFAULT_RULES)?;
    module.add_class::<Filter>()?;
    module.add_function(wrap_pyfunction!(measure, module)?)?;
    module.add_function(wrap_pyfunction!(signal_names, module)?)?;
    Ok(())
}
