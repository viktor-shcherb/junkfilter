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

/// A junk filter built from a TOML configuration of rules and a model, by
/// default `DEFAULT_CONFIG`.
#[pyclass(frozen, module = "junkfilter")]
struct Filter {
    engine: Engine,
}

fn config_error(error: &junkfilter::ConfigError) -> PyErr {
    PyErr::new::<PyValueError, _>(error.to_string())
}

#[pymethods]
impl Filter {
    #[new]
    #[pyo3(signature = (config = junkfilter::DEFAULT_CONFIG, family = None))]
    fn new(config: &str, family: Option<&str>) -> PyResult<Filter> {
        let engine = Engine::new(config).map_err(|error| config_error(&error))?;
        let engine = match family {
            Some(family) => engine
                .with_family(family)
                .map_err(|error| config_error(&error))?,
            None => engine,
        };
        Ok(Filter { engine })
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

    /// The source family whose model threshold decides, or None without a
    /// model.
    #[getter]
    fn family(&self) -> Option<String> {
        self.engine.model().map(|model| model.family().to_owned())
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

    /// For each document, the names of every rule that fires, followed by
    /// `model` when the model's score reaches the threshold.
    fn explain<'py>(&self, texts: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyList>> {
        let py = texts.py();
        let strings = strings_of(texts)?;
        let threshold = self.engine.model().map(junkfilter::Model::threshold);
        let explanations = run(py, &strings, |text, workspace| {
            self.engine.explain(text, workspace)
        });
        let names: Vec<Bound<'py, PyString>> = self
            .engine
            .rules()
            .iter()
            .map(|rule| PyString::new(py, &rule.name))
            .collect();
        let model = PyString::new(py, MODEL);
        let lists = explanations
            .iter()
            .map(|explanation| {
                let fires = matches!((explanation.score, threshold), (Some(score), Some(threshold)) if score >= threshold);
                PyList::new(
                    py,
                    explanation
                        .rules
                        .iter()
                        .filter_map(|&index| names.get(index))
                        .chain(fires.then_some(&model)),
                )
            })
            .collect::<PyResult<Vec<_>>>()?;
        PyList::new(py, lists)
    }

    /// The model's score of each document.
    fn score<'py>(&self, texts: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyList>> {
        let leaves = self.model_explanations(texts)?;
        let py = texts.py();
        PyList::new(py, leaves.iter().map(|explanation| explanation.score))
    }

    /// For each document, the index within its tree of the leaf each tree
    /// of the model reaches.
    fn leaves<'py>(&self, texts: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyList>> {
        let explanations = self.model_explanations(texts)?;
        let py = texts.py();
        let lists = explanations
            .iter()
            .map(|explanation| PyList::new(py, &explanation.leaves))
            .collect::<PyResult<Vec<_>>>()?;
        PyList::new(py, lists)
    }
}

/// The name `explain` reports for the model.
const MODEL: &str = "model";

impl Filter {
    fn model_explanations(
        &self,
        texts: &Bound<'_, PyAny>,
    ) -> PyResult<Vec<junkfilter::Explanation>> {
        if self.engine.model().is_none() {
            return Err(PyErr::new::<PyValueError, _>("the filter has no model"));
        }
        let strings = strings_of(texts)?;
        Ok(run(texts.py(), &strings, |text, workspace| {
            self.engine.explain(text, workspace)
        }))
    }
}

/// Every signal of each document, as a dict from signal name to an
/// `array.array` of doubles with one value per document. Boilerplate
/// signals count the table lines found on at least `min_site_share` of
/// the sites of the table's sample.
#[pyfunction]
#[pyo3(signature = (texts, min_site_share = 0.0))]
fn measure<'py>(texts: &Bound<'py, PyAny>, min_site_share: f64) -> PyResult<Bound<'py, PyDict>> {
    let py = texts.py();
    let strings = strings_of(texts)?;
    let measurer =
        Measurer::with_min_site_share(min_site_share).map_err(|error| config_error(&error))?;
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
    module.add("DEFAULT_CONFIG", junkfilter::DEFAULT_CONFIG)?;
    module.add_class::<Filter>()?;
    module.add_function(wrap_pyfunction!(measure, module)?)?;
    module.add_function(wrap_pyfunction!(signal_names, module)?)?;
    Ok(())
}
