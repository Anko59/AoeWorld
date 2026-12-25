"""Which game to play next: the strength of every AI with its uncertainty, and the seats that tell most.

Strength is the fitness (`games.fitness`) an AI reaches in a 20-realm game, less that of the average AI. One model
holds all finished games together: a seat's fitness is its AI's strength, less that of the others in the
game, plus how good the start is, plus luck. Games on the same map and seed share their
starts, so the model learns a start from all that had it and takes its luck out.

The numbers below were measured on 211 large games and 136 duels (2026-12-24).
"""

import math
import random

SPREAD = 0.05  # how much the true strength differs between AIs (one standard deviation)
START = 0.009  # variance of a seat's fitness from its start
LUCK = 0.024  # variance left when AI and start are known; the map itself adds next to nothing
# What a game of each size says: how much of a difference in strength shows there, the variance of one fitness,
# and its core-seconds. The winner of a duel has all, so differences look larger there, and luck far larger. The
# measured 4.1 of a duel is uncertain by 1.7 and taken lower; four and eight realms are drawn between.
SIZES = {"duel": (2.5, 0.75, 96), "ffa4": (2.0, 0.12, 199), "ffa8": (1.5, 0.06, 350), "ffa20": (1.0, LUCK, 730)}
BEST = 5  # the first question: could it be among the best five; the second: which one is the best
GAMES_PER_MAP = 8  # on one map and seed, then new starts
MOST_SEATS = 5  # of one AI in one game: more would mostly outlast each other
UNLIKELY = 0.01  # an AI with a smaller chance to be among the best five gets no more games
DRAWS = 400


def worth(stage):
    """What a core-second of such a game tells, for all its seats together."""
    shown, luck, seconds = SIZES[stage]
    return {"duel": 2, "ffa4": 4, "ffa8": 8, "ffa20": 20}[stage] * shown**2 / luck / seconds


def scores(fitness):
    """Each seat's fitness less the mean of the others."""
    total, others = sum(fitness), len(fitness) - 1
    return [mine - (total - mine) / others for mine in fitness]


class Estimate:
    """The strength of the AIs `names`: `mean`, and draws from what is still possible (`draw`)."""

    def __init__(self, games, names, chance=None):
        self.names, self.chance = list(names), chance or random.Random(0)
        self.at = {name: i for i, name in enumerate(self.names)}
        size = len(self.names)
        self.precision = [[0.0] * size for _ in range(size)]
        for i in range(size):
            self.precision[i][i] = 1 / SPREAD**2
        self.told = [0.0] * size
        starts = {}
        for number, game in enumerate(games):
            if any(name not in self.at for name in game["seats"]) or game["stage"] not in SIZES:
                continue
            seats = [self.at[name] for name in game["seats"]]
            shown, luck, _ = SIZES[game["stage"]]
            others = len(seats) - 1
            count = {i: seats.count(i) for i in set(seats)}
            for seat, (mine, score) in enumerate(zip(seats, scores(game["fitness"]))):
                row = {i: -shown * n / others for i, n in count.items()}
                row[mine] += shown * (1 + 1 / others)
                self.add(row, score, 1 / luck)
                if game["stage"] == "ffa20":
                    key = (game.get("series") or number, seat)
                    whole = starts.setdefault(key, [0, 0.0, {}])
                    whole[0] += 1
                    whole[1] += score
                    for i, value in row.items():
                        whole[2][i] = whole[2].get(i, 0.0) + value
        for count, total, row in starts.values():  # the start's own luck, taken out
            self.add(row, total, -START / (LUCK + count * START) / LUCK)
        self.solve()

    def add(self, row, score, weight):
        for i, a in row.items():
            self.told[i] += weight * a * score
            line = self.precision[i]
            for j, b in row.items():
                line[j] += weight * a * b

    def solve(self):
        size, low = len(self.names), []
        for i in range(size):
            line = []
            for j in range(i + 1):
                rest = self.precision[i][j] - sum(a * b for a, b in zip(line, low[j] if j < i else line))
                line.append(math.sqrt(max(rest, 1e-12)) if i == j else rest / low[j][j])
            low.append(line)
        half = []
        for i in range(size):
            half.append((self.told[i] - sum(a * b for a, b in zip(low[i], half))) / low[i][i])
        self.columns = [[(j, low[j][i]) for j in range(i + 1, size)] for i in range(size)]
        self.diagonal = [low[i][i] for i in range(size)]
        self.mean = self.back(half)

    def back(self, right):
        out = [0.0] * len(right)
        for i in reversed(range(len(right))):
            out[i] = (right[i] - sum(value * out[j] for j, value in self.columns[i])) / self.diagonal[i]
        return out

    def draw(self):
        """One possible truth: strengths that the games so far allow, as often as they are likely."""
        return [m + d for m, d in zip(self.mean, self.back([self.chance.gauss(0, 1) for _ in self.names]))]

    def draws(self, count=DRAWS):
        return [self.draw() for _ in range(count)]


def ranked(draw, among):
    return sorted(among, key=lambda i: -draw[i])


def chances(estimate, among, draws):
    """{name: (chance to be among the best five, chance to be the best)} for the names in `among`."""
    index = [estimate.at[name] for name in among]
    top, first = dict.fromkeys(index, 0), dict.fromkeys(index, 0)
    for draw in draws:
        order = ranked(draw, index)
        first[order[0]] += 1
        for i in order[:BEST]:
            top[i] += 1
    return {estimate.names[i]: (top[i] / len(draws), first[i] / len(draws)) for i in index}


def seats(estimate, among, draws, chance, count=20, always=()):
    """Who sits in the next game. Each seat goes to an AI about which two possible truths disagree: in turn on
    which AI is the best, and on who is among the best five. So a seat goes where the answer is still open."""
    index, out = [estimate.at[name] for name in among], [estimate.at[name] for name in always]
    most = max(MOST_SEATS, math.ceil(count / len(index)))
    orders = {}

    def order():
        number = chance.randrange(len(draws))
        if number not in orders:
            orders[number] = ranked(draws[number], index)
        return orders[number]

    while len(out) < count:
        free = [i for i in index if out.count(i) < most]
        pick = None
        for _ in range(40):
            one, two = order(), order()
            if len(out) % 2:
                open_ = [one[0], two[0]] if one[0] != two[0] else []
            else:
                open_ = list(set(one[:BEST]) ^ set(two[:BEST]))
            open_ = [i for i in open_ if i in free]
            if open_:
                pick = chance.choice(open_)
                break
        out.append(chance.choice(free) if pick is None else pick)
    return [estimate.names[i] for i in out]


def seated(names, before, chance):
    """The names on seats: each on starts it had least often in the games `before` on the same map and seed."""
    names, free, out = list(names), list(range(len(names))), [None] * len(names)
    chance.shuffle(names)
    for name in names:
        had = {seat: sum(game[seat] == name for game in before) for seat in free}
        least = min(had.values())
        seat = chance.choice([s for s in free if had[s] == least])
        free.remove(seat)
        out[seat] = name
    return out
