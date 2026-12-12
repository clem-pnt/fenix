import argparse
import sys

from common import holes, load


def main():
    parser = argparse.ArgumentParser(description="List en-US strings that a locale file does not translate yet, in catalog format.")
    parser.add_argument("locale", nargs="?", default="fr")
    parser.add_argument("--prefix", action="append", default=[], help="only keys starting with this prefix (repeatable)")
    parser.add_argument("--limit", type=int, default=0)
    args = parser.parse_args()
    en = load("en.yml")
    done = load(f"{args.locale}.yml")
    count = 0
    for key, (value, _) in en.items():
        if key in done or (args.prefix and not any(key.startswith(p) for p in args.prefix)):
            continue
        sys.stdout.write(f'{key}: "{value}"\n')
        count += 1
        if args.limit and count >= args.limit:
            break
    bad = [k for k, (v, _) in done.items() if k in en and holes(v) != holes(en[k][0])]
    for k in bad:
        sys.stderr.write(f"placeholder mismatch: {k}\n")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
