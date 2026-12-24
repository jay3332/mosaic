# Builds the specification. Needs the `typst` command, or Python with the `typst` package.

TYPST := $(shell command -v typst 2>/dev/null)
PYTHON ?= python3
SOURCES := $(shell find src assets -type f)

.PHONY: all check tables watch clean

all: dist/index.pdf

dist/index.pdf: $(SOURCES) build.py Makefile
	@mkdir -p dist
ifneq ($(TYPST),)
	$(TYPST) compile --root . --font-path assets/fonts src/index.typ $@
else
	$(PYTHON) build.py --output $@
endif

# The grammar against the library, the examples and the text itself; the models of chapters 11 and 14; the generated tables; then
# references and warnings.
check:
	$(PYTHON) check_grammar.py
	$(PYTHON) check_grammar.py model/scenarios/*.mos
	$(PYTHON) model/check_turns.py
	$(PYTHON) model/check_layout.py
	$(PYTHON) properties.py --check
	$(PYTHON) diagnostics.py --check
	$(PYTHON) build.py --check

# Tables that are made from the sources of the library and the compiler.
tables:
	$(PYTHON) properties.py
	$(PYTHON) diagnostics.py

watch:
ifneq ($(TYPST),)
	@mkdir -p dist
	$(TYPST) watch --root . --font-path assets/fonts src/index.typ dist/index.pdf
else
	@echo "make watch needs the typst command: https://typst.app"; exit 1
endif

clean:
	rm -rf dist
