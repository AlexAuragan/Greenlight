#!/usr/bin/env python3
"""Create a fresh manual GL-021 test project; never modify an existing directory."""
import argparse
import json
from pathlib import Path
import shutil
import tempfile


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("destination", nargs="?", type=Path)
    parser.add_argument("--model", default="qwen3.5:9b")
    parser.add_argument("--base-url", default="http://localhost:11434/v1")
    args = parser.parse_args()
    if not args.model.strip():
        parser.error("--model must name an installed model")
    source = Path(__file__).resolve().parent
    if args.destination is None:
        destination = Path(tempfile.mkdtemp(prefix="greenlight-gl021-"))
    else:
        destination = args.destination.expanduser().absolute()
        try:
            destination.mkdir(parents=True, exist_ok=False)
        except FileExistsError:
            parser.error(f"destination already exists; choose a fresh directory: {destination}")
    shutil.copytree(source / "test-project", destination, dirs_exist_ok=True,
                    ignore=shutil.ignore_patterns("__pycache__", "*.pyc"))
    control = destination / ".greenlight"
    shutil.copytree(source / "workflows", control / "workflows")
    config = f"""provider:
  base_url: {json.dumps(args.base_url)}
  auth: none
  model: {json.dumps(args.model)}
  reasoning_effort: none
  max_tokens: 4096
  pricing_discovery: false
permissions:
  read: ask
  write: ask
  shell: deny
  web: deny
session:
  max_artifact_bytes: 100000
  max_conversation_bytes: 256000
manager:
  enabled: false
"""
    (control / "config.yaml").write_text(config)
    shutil.copyfile(source / "MANUAL-TEST.md", destination / "MANUAL-TEST.md")
    print(f"Created: {destination}")
    print(f"Model: {args.model} | Endpoint: {args.base_url} | No API key")
    print("cd into this directory, then run: greenlight models")
    print("Read MANUAL-TEST.md before starting; initial unit tests intentionally fail.")
    print("This script makes no provider request and does not start Ollama.")


if __name__ == "__main__":
    main()
