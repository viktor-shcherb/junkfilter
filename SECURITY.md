# Security policy

## Supported versions

junkfilter has not reached a stable version yet, and only the latest
release is supported.

## What counts as a security problem

junkfilter reads text from untrusted sources such as scraped web pages.
A report is a security problem when an input can harm the program that
runs it:

- a crash or panic, in Rust or through the Python binding;
- a hang, or memory or time far out of proportion to the size of the
  input;
- any memory-safety problem.

A document that junkfilter removes or keeps wrongly is an ordinary bug.
Report it in public with the
[wrong-decision form](https://github.com/viktor-shcherb/junkfilter/issues/new/choose).

## Reporting a vulnerability

Please do not open a public issue for a security problem. Report it
privately through
[GitHub private vulnerability reporting](https://github.com/viktor-shcherb/junkfilter/security/advisories/new)
(the Security tab of the repository, then "Report a vulnerability").
Include the input that triggers the problem, reduced as far as you can,
the junkfilter version or commit, and what happened.
