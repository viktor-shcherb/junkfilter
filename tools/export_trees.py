"""Write a trained scikit-learn HistGradientBoostingClassifier as a junkfilter model.

Usage: export_trees.py MODEL.pkl OUT.toml FAMILY=THRESHOLD [FAMILY=THRESHOLD ...]

MODEL.pkl holds a dict with `model`, the classifier fitted on junkfilter signals with junk as
class 1, and `signals`, the signal name of each feature column. The first family is the
model's default. The output is the `[model]` table of a filter configuration; append rules
to it or use it alone.
"""

import json
import pickle
import sys
from typing import Any


def export(model: Any, signals: list[str], thresholds: dict[str, float]) -> str:
    """The `[model]` TOML of a fitted binary HistGradientBoostingClassifier."""
    if list(model.classes_) != [False, True] and list(model.classes_) != [0, 1]:
        raise ValueError(f"expected classes [0, 1], got {list(model.classes_)}")
    if model.n_features_in_ != len(signals):
        raise ValueError(f"the model has {model.n_features_in_} features, not {len(signals)}")
    families = ", ".join(f"{family} = {threshold!r}" for family, threshold in thresholds.items())
    lines = [
        "[model]",
        f"signals = {json.dumps(signals)}",
        f"baseline = {float(model._baseline_prediction.ravel()[0])!r}",
        f'family = "{next(iter(thresholds))}"',
        f"thresholds = {{ {families} }}",
    ]
    for (predictor,) in model._predictors:
        nodes = predictor.nodes
        if nodes["is_categorical"].any():
            raise ValueError("categorical splits are not supported")
        columns: dict[str, list[float]] = {
            name: [] for name in ("signal", "split", "left", "right", "value")
        }
        for node in nodes:
            leaf = bool(node["is_leaf"])
            columns["signal"].append(-1 if leaf else int(node["feature_idx"]))
            columns["split"].append(0.0 if leaf else float(node["num_threshold"]))
            columns["left"].append(0 if leaf else int(node["left"]))
            columns["right"].append(0 if leaf else int(node["right"]))
            columns["value"].append(float(node["value"]) if leaf else 0.0)
        lines += ["", "[[model.trees]]"]
        lines += [f"{name} = [{', '.join(map(repr, values))}]" for name, values in columns.items()]
    return "\n".join(lines) + "\n"


def main() -> None:
    model_path, out_path, *pairs = sys.argv[1:]
    if not pairs:
        sys.exit(__doc__)
    thresholds = {family: float(value) for family, value in (pair.split("=", 1) for pair in pairs)}
    with open(model_path, "rb") as f:
        saved = pickle.load(f)
    with open(out_path, "w") as f:
        f.write(export(saved["model"], saved["signals"], thresholds))


if __name__ == "__main__":
    main()
