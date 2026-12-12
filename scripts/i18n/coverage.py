import argparse
import sys

from common import load


def main():
    parser = argparse.ArgumentParser(description="Translation coverage of an Ignis locale against en.yml.")
    parser.add_argument("locale", nargs="?", default="fr")
    parser.add_argument("--missing", action="store_true", help="print the untranslated keys")
    args = parser.parse_args()
    en = load("en.yml")
    tr = load(f"{args.locale}.yml")
    translated = [k for k in en if k in tr]
    review = [k for k in translated if tr[k][1]]
    unknown = [k for k in tr if k not in en]
    pct = 100.0 * len(translated) / len(en) if en else 0.0
    print(f"{args.locale}: {len(translated)}/{len(en)} keys translated ({pct:.1f}%), {len(review)} marked for review")
    for k in unknown:
        print(f"unknown key: {k}")
    if args.missing:
        for k in en:
            if k not in tr:
                print(k)
    return 1 if unknown else 0


if __name__ == "__main__":
    sys.exit(main())
