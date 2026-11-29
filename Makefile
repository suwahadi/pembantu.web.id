TAILWIND_VERSION := 3.4.17
TAILWIND := bin/tailwindcss
CSS_IN := assets/app.css
CSS_OUT := static/dist/app.css

.PHONY: tools css css-watch run seed check test prepare

tools: $(TAILWIND)

$(TAILWIND):
	mkdir -p bin
	curl -sSL -o $(TAILWIND) https://github.com/tailwindlabs/tailwindcss/releases/download/v$(TAILWIND_VERSION)/tailwindcss-linux-x64
	chmod +x $(TAILWIND)

css: $(TAILWIND)
	$(TAILWIND) -c tailwind.config.js -i $(CSS_IN) -o $(CSS_OUT) --minify

css-watch: $(TAILWIND)
	$(TAILWIND) -c tailwind.config.js -i $(CSS_IN) -o $(CSS_OUT) --watch

run: css
	cargo run --bin pembantu -- serve

seed:
	cargo run --bin pembantu -- seed

check:
	cargo fmt --all --check
	cargo clippy --workspace --all-targets -- -D warnings

test:
	cargo test --workspace

prepare:
	cargo sqlx prepare --workspace
