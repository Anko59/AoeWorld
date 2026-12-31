"""`python3 -m league.stats`: summarises every stored game that has no summary yet."""

import argparse

from . import collect

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("--logs", action="append", default=[], help="a further folder of event logs")
print(f"{collect(logs=parser.parse_args().logs, note=print)} games summarised")
