# Releasing junkfilter

## Branches

Changes accumulate on `dev`. `main` moves only at releases, by a
fast-forward to the commit being released.

## Versions

Versions follow [PEP 440](https://peps.python.org/pep-0440/) on PyPI and
the matching SemVer form in Cargo: `0.1.0a1` on PyPI is `0.1.0-a1` in
`Cargo.toml`. Between releases, `dev` carries the next version with a
`.dev0` suffix.

## Cutting a release

1. On `dev`, move the fragments in `changes/` into a new section of
   `CHANGELOG.md` headed `## <version> (<date>)`, set the version in
   `Cargo.toml`, and commit.
2. Once the `wheels` workflow of that commit has passed, download its
   `throughput` artifact into `bench/`, check that the `commit` it names
   is the commit of step 1, run `cargo xtask throughput --readme` so
   that the README states the measurement, and commit both files. The
   figures describe the engine of the release, which this commit does
   not change.

   ```sh
   gh run download <run-id> --name throughput --dir bench
   cargo xtask throughput --readme
   ```
3. Fast-forward `main` to the commit of step 2 and push it.
4. Tag the commit `v<version>`, such as `v0.1.0a1`, and push the tag.
5. The `wheels` workflow builds the source distribution and the wheels,
   tests them, publishes them to PyPI through trusted publishing and
   creates the GitHub release with the changelog section as its notes.
6. On `dev`, set the next `.dev0` version.

## Publishing setup

PyPI publishing uses a trusted publisher for the repository's
`wheels.yml` workflow in the `pypi` environment. No token is stored in
the repository.
