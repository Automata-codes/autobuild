#!/bin/sh
# BUG: tests live in the project root, not a tests/ directory.
python3 -m unittest discover -s tests -v
