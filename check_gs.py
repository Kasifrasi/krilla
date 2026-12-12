#!/usr/bin/env python3

"""
Check stored PDFs with Ghostscript, rendering attachment fixtures directly.
"""

import subprocess
import sys
from pathlib import Path
from concurrent.futures import ProcessPoolExecutor, as_completed
import os


def process_pdf(pdf_path, gs_bin):
    print(f"Processing: {pdf_path}")

    # pdfwrite warns that it cannot preserve embedded files in these PDF/A-4f
    # fixtures. Render their pages and leave attachment validation to veraPDF.
    render = Path(pdf_path).stem in {
        "validate_pdf_a4f_full_example",
        "embedded_font_a4f",
        "combined_A4F",
        "actions_A4F",
        "document_scripts_A4F",
    }
    device = ["-sDEVICE=png16m", "-r72", "-dPDFSTOPONERROR"] if render else ["-sDEVICE=pdfwrite"]
    try:
        result = subprocess.run(
            [
                gs_bin,
                *device,
                "-dNOPAUSE",
                "-dBATCH",
                "-sOutputFile=/dev/null",
                str(pdf_path),
            ],
            capture_output=True,
            text=True,
        )

        output = result.stdout + result.stderr

        if result.returncode or "error" in output.lower():
            print(output)
            return (pdf_path, False)

        return (pdf_path, True)

    except Exception as e:
        print(f"Exception processing {pdf_path}: {e}")
        return (pdf_path, False)


def main():
    pdf_dir = Path("store/")
    gs_bin = os.environ.get("GHOSTSCRIPT_BIN", "gs")

    pdf_files = [str(file) for file in pdf_dir.rglob("*.pdf")]

    if not pdf_files:
        print("No PDF files found")
        return 0

    had_errors = False

    max_workers = os.cpu_count() or 1

    with ProcessPoolExecutor(max_workers=max_workers) as executor:
        futures = {executor.submit(process_pdf, pdf, gs_bin): pdf for pdf in pdf_files}

        for future in as_completed(futures):
            pdf_path, success = future.result()
            if not success:
                had_errors = True

    return 1 if had_errors else 0


if __name__ == "__main__":
    sys.exit(main())
