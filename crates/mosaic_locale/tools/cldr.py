#!/usr/bin/env python3
"""Generates the files in data/ from Unicode's CLDR.

    npm install cldr-core@48.2.0 cldr-dates-full@48.2.0 cldr-numbers-full@48.2.0 cldr-misc-full@48.2.0 \
        cldr-units-full@48.2.0 cldr-localenames-full@48.2.0
    python3 -I tools/cldr.py node_modules

The README says what the lines of cldr.txt mean. Everything that the program can't do is an error here, so that a new
version of CLDR can't bring something that is silently shown wrong.
"""

import json
import re
import sys
from pathlib import Path

CLDR = Path(sys.argv[1])
OUT = Path(__file__).resolve().parents[1] / "data"
# Between fields, and between forms of plural in a field.
FIELD, FORM = "|", "~"
FORMS = ["zero", "one", "two", "few", "many", "other"]
DAYS = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"]
UNITS = """
mm length-millimeter
cm length-centimeter
m length-meter
km length-kilometer
in length-inch
ft length-foot
yd length-yard
mi length-mile
nmi length-nautical-mile
mg mass-milligram
g mass-gram
kg mass-kilogram
t mass-tonne
oz mass-ounce
lb mass-pound
ml volume-milliliter
cl volume-centiliter
l volume-liter
floz volume-fluid-ounce
cup volume-cup
pt volume-pint
gal volume-gallon
m2 area-square-meter
km2 area-square-kilometer
ha area-hectare
ft2 area-square-foot
ac area-acre
c temperature-celsius
f temperature-fahrenheit
kmh speed-kilometer-per-hour
ms speed-meter-per-second
mph speed-mile-per-hour
kn speed-knot
kcal energy-kilocalorie
kj energy-kilojoule
kwh energy-kilowatt-hour
w power-watt
kw power-kilowatt
v electric-volt
hz frequency-hertz
bar pressure-bar
hpa pressure-hectopascal
b digital-byte
kb digital-kilobyte
mb digital-megabyte
gb digital-gigabyte
tb digital-terabyte
deg angle-degree
"""
UNITS = dict(line.split() for line in UNITS.split("\n") if line)


def read(path):
    with open(CLDR / path, encoding="utf-8") as file:
        return json.load(file)


def supplemental(name):
    return read(f"cldr-core/supplemental/{name}.json")["supplemental"]


COVERAGE = read("cldr-core/coverageLevels.json")["effectiveCoverageLevels"]
PLURALS = supplemental("plurals")["plurals-type-cardinal"]
ORDINALS = supplemental("ordinals")["plurals-type-ordinal"]
PARENTS = supplemental("parentLocales")["parentLocales"]["parentLocale"]
CURRENCIES = {
    code
    for uses in supplemental("currencyData")["currencyData"]["region"].values()
    for use in uses
    for code, when in use.items()
    if "_to" not in when and when.get("_tender") != "false"
}
PERIODS = supplemental("dayPeriods")["dayPeriodRuleSet"]
LIKELY = supplemental("likelySubtags")["likelySubtags"]


def rule(rules):
    """`i = 1 and v = 0 @integer 1` as `i=1&v=0`. Forms in their order, without `other`."""
    out = []
    for form in FORMS[:-1]:
        text = (rules or {}).get(f"pluralRule-count-{form}")
        if text:
            text = text.split("@")[0].strip()
            text = text.replace(" and ", "&").replace(" or ", "/").replace(" ", "")
            assert re.fullmatch(r"[nivwftce0-9%=!,.&/]+", text), text
            out.append(f"{form[0] if form != 'two' else '2'}:{text}")
    return ";".join(out)


def split_tag(tag):
    language, *rest = tag.split("-")
    script = rest.pop(0) if rest and len(rest[0]) == 4 and rest[0].isalpha() else None
    region = rest.pop(0) if rest and re.fullmatch(r"[A-Z]{2}|\d{3}", rest[0]) else None
    return language, script, region, rest


def usual_script(language, region=None):
    likely = LIKELY.get(f"{language}-{region}") if region else None
    return split_tag(likely or LIKELY.get(language, f"{language}-Latn"))[1]


def pieces(pattern):
    """What is in quotes, and the runs of letters and of other characters between."""
    return [m[0] for m in re.finditer(r"'[^']*'|([A-Za-z])\1*|[^A-Za-z']+", pattern)]


def widths(pattern):
    """How many letters each field has: `{"d": 1, "M": 4}` for `d. MMMM`. Days of the week with one to three are the same."""
    out = {}
    for piece in pieces(pattern):
        letter = {"L": "M", "c": "E"}.get(piece[0], piece[0])
        if letter.isascii() and letter.isalpha():
            out[letter] = max(len(piece), 3 if letter == "E" else 0, out.get(letter, 0))
    return out


def nearest(names, wanted):
    """The name of the pattern whose fields are nearest, as ICU finds it. It has the same fields."""
    best, least = None, 0x1000
    for name in names:
        has = widths(name.split("-")[0])
        if has.keys() != wanted.keys():
            continue
        # A name of a month isn't near its number.
        distance = sum(0x100 if k == "M" and (has[k] > 2) != (wanted[k] > 2) else abs(has[k] - wanted[k]) for k in has)
        if distance < least:
            best, least = name, distance
    return best


def wider(pattern, has, wanted):
    """The pattern with fields as wide as wanted, if they are as wide as its name says."""
    out = []
    for piece in pieces(pattern):
        letter = {"L": "M", "c": "E"}.get(piece[0], piece[0])
        count = max(len(piece), 3) if letter == "E" else len(piece)
        if letter in wanted and has[letter] == count < wanted[letter]:
            piece = piece[0] * wanted[letter]
        out.append(piece)
    return "".join(out)


def hours_go_to_12(tag):
    """What people prefer in a region, or in the usual one of the language."""
    language, _, region, _ = split_tag(tag)
    region = region or usual_region(tag)
    hours = supplemental("timeData")["timeData"]
    return (hours.get(f"{language}-{region}") or hours.get(region) or hours["001"])["_preferred"][0] in "hK"


def usual_region(tag):
    language, script, region, _ = split_tag(tag)
    return region or split_tag(LIKELY.get(tag) or LIKELY.get(language) or "und-Latn-001")[2]


def week_of(region):
    """The first day of the week, and the first and last day of the weekend, as numbers from Monday, 0."""
    week = supplemental("weekData")["weekData"]
    return [str(DAYS.index(week[k].get(region, week[k]["001"]))) for k in ("firstDay", "weekendStart", "weekendEnd")]


def first_days(tag):
    """For the usual region of a language. For others see shared.txt."""
    return week_of(usual_region(re.sub(r"-([A-Z]{2}|\d{3})$", "", tag)))


class Table:
    """What is kept of a locale: for each part a list of fields, or a map for `c`, `u` and `U`."""

    def __init__(self, tag):
        self.tag = tag
        language = split_tag(tag)[0]
        numbers = read(f"cldr-numbers-full/main/{tag}/numbers.json")["main"][tag]["numbers"]
        currencies = read(f"cldr-numbers-full/main/{tag}/currencies.json")["main"][tag]["numbers"]["currencies"]
        dates = read(f"cldr-dates-full/main/{tag}/ca-gregorian.json")["main"][tag]["dates"]["calendars"]["gregorian"]
        words = read(f"cldr-dates-full/main/{tag}/dateFields.json")["main"][tag]["dates"]["fields"]
        lists = read(f"cldr-misc-full/main/{tag}/listPatterns.json")["main"][tag]["listPatterns"]
        units = read(f"cldr-units-full/main/{tag}/units.json")["main"][tag]["units"]
        # Portuguese has other rules in Portugal, and with that in Africa.
        plurals = PLURALS.get("pt-PT" if "pt-PT" in (tag, PARENTS.get(tag)) else language, {})
        self.forms = [f for f in FORMS if f"pluralRule-count-{f}" in plurals] or ["other"]
        self.parts = {"p": [rule(plurals)], "o": [rule(ORDINALS.get(language))], "f": first_days(tag)}
        self.numbers(numbers, currencies)
        self.dates(dates)
        self.words(words)
        self.lists(lists, units)

    def counted(self, patterns, prefix):
        """The text for each form of plural in the order of the language, or one if all are the same."""
        other = patterns.get(f"{prefix}other")
        if other is None:
            return ""
        texts = [self.with_holes(patterns.get(f"{prefix}{form}", other)) for form in self.forms]
        return texts[-1] if len(set(texts)) == 1 else FORM.join(texts)

    def with_holes(self, pattern):
        """`{0}` as `#`, `{1}` as `@`, and no quotes."""
        assert not re.search("[#@]", pattern), (self.tag, pattern)
        return re.sub(r"'([^']+)'", r"\1", pattern).replace("{0}", "#").replace("{1}", "@")

    def numbers(self, numbers, currencies):
        system = numbers["defaultNumberingSystem"]
        marks = numbers[f"symbols-numberSystem-{system}"]
        zero = {"latn": "0", "arab": "٠", "arabext": "۰", "beng": "০", "deva": "०", "mymr": "၀"}[system]

        def grouping(pattern):
            whole = re.search(r"[#0,]+", pattern)[0].split(",")
            assert len(whole) > 1, pattern
            sizes = [len(whole[-1])] + ([len(whole[-2])] if len(whole) > 2 else [])
            return "" if sizes in ([3], [3, 3]) else "2"

        def simple(pattern):
            """`¤ #,##0.00;¤ -#,##0.00` as `¤ #;¤ -#`."""
            return re.sub(r"[#0,]+(\.[0#]+)?", "#", pattern)

        decimal = numbers[f"decimalFormats-numberSystem-{system}"]
        self.parts["n"] = [marks["decimal"], marks["group"], marks["minusSign"], marks["percentSign"], "" if zero == "0" else zero,
                           grouping(decimal["standard"]), numbers["minimumGroupingDigits"].replace("1", ""),
                           simple(numbers[f"percentFormats-numberSystem-{system}"]["standard"])]
        assert simple(decimal["standard"]) == "#"
        money = numbers[f"currencyFormats-numberSystem-{system}"]
        pattern, letters = simple(money["standard"]), simple(money.get("standard-alphaNextToNumber", money["standard"]))
        self.parts["$"] = [pattern, "" if letters == pattern else letters, marks.get("currencyDecimal", ""), marks.get("currencyGroup", ""),
                           "" if grouping(money["standard"]) == self.parts["n"][5] else grouping(money["standard"]) or "3"]
        self.parts["c"] = {code: self.symbol(code, c) for code, c in currencies.items() if code in CURRENCIES}
        self.parts["c"] = {code: symbol for code, symbol in self.parts["c"].items() if symbol != code}
        short, out, last = decimal["short"]["decimalFormat"], [], None
        for power in range(3, 15):
            texts = {f: short.get(f"1{'0' * power}-count-{f}") for f in self.forms}
            other = texts["other"]
            texts = [t if t is not None else other for t in texts.values()]
            digits = len(re.search("0+", other)[0])
            if other == "0":
                item = "-"
            else:
                texts = [re.sub("0+", "#", t).replace("'", "") for t in texts]
                texts = [t if t.partition(";")[2] != f"-{t.partition(';')[0]}" else t.partition(";")[0] for t in texts]
                texts = texts[-1] if len(set(texts)) == 1 else FORM.join(texts)
                item = "" if last == (digits - 1, texts) else f"{digits}{texts}"
                last = (digits, texts)
            out.append(item)
        self.parts["k"] = out

    def symbol(self, code, currency):
        """`$`, or a pattern if the currency has its own: `€#` in the English of Europe, and `#$#`, where 5$00 is written."""
        symbol = currency.get("symbol", code)
        pattern = currency.get("pattern")
        if currency.get("decimal"):
            assert symbol == "\u200b" and not pattern, (self.tag, currency)
            return f"#{currency['decimal']}#"
        return re.sub(r"[#0,]+(\.[0#]+)?", "#", pattern).replace("¤", symbol) if pattern else symbol

    def dates(self, dates):
        def names(kind, width, context, keys):
            found = dates[kind][context][width]
            return [found[key] for key in keys]

        def alone(kind, width, keys):
            own = names(kind, width, "stand-alone", keys)
            return [""] if own == names(kind, width, "format", keys) else own

        months = [str(i) for i in range(1, 13)]
        self.parts["m"] = names("months", "wide", "format", months)
        self.parts["M"] = alone("months", "wide", months)
        self.parts["s"] = names("months", "abbreviated", "format", months)
        self.parts["S"] = alone("months", "abbreviated", months)
        self.parts["w"] = names("days", "wide", "format", DAYS)
        self.parts["W"] = alone("days", "wide", DAYS)
        self.parts["x"] = names("days", "abbreviated", "format", DAYS)
        self.parts["X"] = alone("days", "abbreviated", DAYS)
        self.parts["y"] = names("days", "narrow", "stand-alone", DAYS)
        periods = dates["dayPeriods"]["format"]["abbreviated"]
        both = dates["dateTimeFormats"]
        known = both["availableFormats"]

        def plain(pattern):
            pattern = pattern["_value"] if isinstance(pattern, dict) else pattern
            # A mistake in the data for Scottish Gaelic: `Y` is the year that a week belongs to.
            return pattern.replace("Y", "y")

        def best(wanted):
            names = [name for name in known if f"{name}-alt-ascii" not in known]
            name = nearest(names, widths(wanted))
            assert name, (self.tag, wanted)
            return wider(plain(known[name]), widths(name), widths(wanted))

        styles = dates["dateFormats"]
        joined = dates.get("dateTimeFormats-atTime", both)
        self.parts["d"] = [plain(styles[name]) for name in ("short", "medium", "long", "full")]
        self.parts["d"] += [best(name) for name in ("MMMMd", "MMMd", "MMMMEEEEd", "MMMEd", "yMMMM", "yMMM", "y")]
        self.parts["d"] += [self.with_holes(plain(joined.get("standard", joined)[name])) for name in ("short", "medium", "long", "full")]
        times = dates["timeFormats"]
        short = plain(times.get("short-alt-ascii", times["short"]))
        medium = plain(times.get("medium-alt-ascii", times["medium"]))
        clock = lambda name: plain(known.get(f"{name}-alt-ascii", known[name]))
        twelve = "h" in short or "K" in short
        self.parts["t"] = [
            "h" if hours_go_to_12(self.tag) else "H",
            short if twelve else clock("hm"), medium if twelve else clock("hms"),
            clock("Hm") if twelve else short, clock("Hms") if twelve else medium, periods["am"], periods["pm"], "",
        ]
        if any("B" in pattern for pattern in self.parts["t"][1:3]):
            # Parts of the day, each with the hour when it begins.
            rules = PERIODS[split_tag(self.tag)[0]]
            starts = {int(rule["_from"][:2]): periods[name] for name, rule in rules.items() if "_from" in rule}
            self.parts["t"][7] = FORM.join(f"{hour}{name}" for hour, name in sorted(starts.items()))
        self.ranges(both["intervalFormats"], plain)
        # Thai writes before the year which calendar it is, because there are two.
        era = f"'{dates['eras']['eraAbbr']['1']}'"
        for key, first, last in ("d", 0, 11), ("t", 1, 5), ("r", 1, None), ("R", 0, None):
            for i in range(first, len(self.parts[key]) if last is None else last):
                # Mongolian has months as Roman numerals, in ranges only.
                pattern = self.parts[key][i].replace("G", era).replace("MMMMM", "MM")
                pattern = re.sub(r"(?<!E)EEE(?!E)", "E", re.sub(r"(?<!c)ccc(?!c)", "c", pattern))
                letters = "".join(piece for piece in pieces(pattern) if piece[0] != "'")
                assert set(re.findall("[A-Za-z]", letters)) <= set("dMLyEchHKmsaB"), (self.tag, pattern)
                self.parts[key][i] = pattern

    def ranges(self, known, plain):
        """Patterns from one day to another."""
        between = self.with_holes(known["intervalFormatFallback"])

        def unless_plain(found, single):
            """Nothing if it is only the one pattern twice."""
            return "" if found == between.replace("#", single).replace("@", single) else found

        def pattern(style, letter):
            wanted = widths(style)
            # In another year, the year is there in any case.
            if letter == "y":
                wanted.setdefault("y", 1)
            names = [name for name in known if name != "intervalFormatFallback" and letter in known[name]]
            name = nearest(names, wanted)
            if not name and "G" in wanted:
                del wanted["G"]
                name = nearest(names, wanted)
            return wider(plain(known[name][letter]), widths(name), wanted) if name else ""

        styles = self.parts["d"][:11]
        self.parts["r"] = [between]
        for i, style in enumerate(styles):
            for letter in "dMy" if i < 8 else "My" if i < 10 else "y":
                single = styles[{4: 2, 5: 1, 6: 3}.get(i, i)] if letter == "y" else style
                self.parts["r"].append(unless_plain(pattern(style, letter), single))
        # With other parts of the day, with the same, and with 24 hours.
        hours, clock, time = known.get("hm", {}), known.get("Hm", {}), self.parts["t"]
        other = "B" if "B" in time[1] else "a"
        # The space before `AM` is as in a single time.
        space = lambda pattern: pattern.replace("\u202fa", " a").replace("a\u202f", "a ") if "\u202f" not in time[1] else pattern
        self.parts["R"] = [
            unless_plain(space(plain(hours.get(other, ""))), time[1]),
            space(plain(hours.get("h", ""))),
            unless_plain(plain(clock.get("H", "")), time[3]),
        ]

    def words(self, fields):
        for width, key in ("", "a"), ("-short", "A"):
            days = fields[f"day{width}"]
            out = [fields[f"second{width}"]["relative-type-0"]] + [days.get(f"relative-type-{i}", "") for i in range(-2, 3)]
            for unit in "minute", "hour", "day", "week", "month", "year":
                for when in "past", "future":
                    out.append(self.counted(fields[unit + width][f"relativeTime-type-{when}"], "relativeTimePattern-count-"))
            self.parts[key] = out

    def lists(self, lists, units):
        def joins(kind):
            """The four patterns, as what stands between two items. If something follows them too, `@` is the second one."""
            found = [lists[f"listPattern-type-{kind}"][key] for key in ("2", "start", "middle", "end")]
            for pattern in found:
                assert re.fullmatch(r"\{0\}[^0]*\{1\}[^0]*", pattern), (self.tag, pattern)
            return [pattern[3:-3] if pattern.endswith("{1}") else self.with_holes(pattern[3:]) for pattern in found]

        self.parts["l"] = joins("standard") + joins("or")
        for width, key, kind in ("long", "h", "unit"), ("short", "H", "unit-short"), ("narrow", "J", "unit-narrow"):
            times = [units[width][f"duration-{unit}"] for unit in ("day", "hour", "minute", "second", "millisecond")]
            self.parts[key] = joins(kind) + [self.counted(unit, "unitPattern-count-") for unit in times]
        for width, key in ("short", "u"), ("long", "U"):
            self.parts[key] = {name: self.counted(units[width][unit], "unitPattern-count-") for name, unit in UNITS.items()}


def lines(table):
    for key, fields in table.parts.items():
        if isinstance(fields, dict):
            fields = [k + v for k, v in fields.items()] if key == "c" else [f"{k}={v}" for k, v in fields.items()]
        for field in fields:
            assert "\n" not in field and FIELD not in field, (table.tag, key, field)
        text = FIELD.join(fields)
        yield f"{key}{text}" if text.strip(FIELD) else None


def difference(own, parent):
    out = []
    for key, fields in own.parts.items():
        before = parent.parts[key]
        if isinstance(fields, dict):
            out += [f"{key}{name}={value}" for name, value in fields.items() if before.get(name) != value]
            out += [f"{key}{name}={name}" for name in before if name not in fields]
        elif len(fields) != len(before):
            # The names for standing alone are there in one of the two only.
            out.append(f"{key}={FIELD.join(fields)}")
        else:
            out += [f"{key}{i}={value}" for i, value in enumerate(fields) if before[i] != value]
    return out


def own_names(bases, regions):
    """What each language is called by the people who speak it, as in a menu."""
    out = []
    for base, tag in sorted(bases.items()):
        found = read(f"cldr-localenames-full/main/{tag}/languages.json")["main"][tag]["localeDisplayNames"]["languages"]
        places = read(f"cldr-localenames-full/main/{tag}/territories.json")["main"][tag]["localeDisplayNames"]["territories"]
        scripts = read(f"cldr-localenames-full/main/{tag}/scripts.json")["main"][tag]["localeDisplayNames"]["scripts"]
        language, script = split_tag(base)[:2]
        name = found.get(base) or found.get(language) or tag
        if base not in found and script:
            name = f"{name} ({scripts[script]})"
        name = name[0].upper() + name[1:]
        out.append(f"{base}={name}")
        for region in sorted(regions.get(base, {})):
            known = found.get(f"{language}-{region}")
            place = known and known[0].upper() + known[1:] or f"{name} ({places.get(region, region)})"
            out.append(f"{base}-{region}={place}")
    return "\n".join(out) + "\n"


def english_names(bases, regions):
    """What messages for people who write programs call languages: "German", "German (Belgium)"."""
    names = lambda kind: read(f"cldr-localenames-full/main/en/{kind}.json")["main"]["en"]["localeDisplayNames"][kind]
    found, places, scripts = names("languages"), names("territories"), names("scripts")
    out = []
    for base in sorted(bases):
        language, script = split_tag(base)[:2]
        name = found.get(base) or f"{found[language]} ({scripts[script]})"
        out.append(f"{base}={name}")
        for region in sorted(regions.get(base, {})):
            known = found.get(f"{language}-{region}")
            out.append(f"{base}-{region}={known or f'{name} ({places.get(region, region)})'}")
    return "\n".join(out) + "\n"


def shared():
    """What belongs to a region or a currency and not to a language."""
    week = supplemental("weekData")["weekData"]
    hours = supplemental("timeData")["timeData"]
    fractions = supplemental("currencyData")["currencyData"]["fractions"]
    out = []

    def line(key, codes):
        out.append(f"{key} {' '.join(sorted(codes))}")

    known = lambda region: re.fullmatch("[A-Z]{2}", region)
    for i, day in enumerate(DAYS):
        found = [r for r, first in week["firstDay"].items() if first == day and known(r)]
        if found and i > 0:
            line(f"first-{i}", found)
    spans = {}
    for region in set(week["weekendStart"]) | set(week["weekendEnd"]):
        if known(region):
            span = tuple(week[k].get(region, week[k]["001"]) for k in ("weekendStart", "weekendEnd"))
            spans.setdefault(span, []).append(region)
    for (first, last), found in sorted(spans.items()):
        if (first, last) != ("sat", "sun"):
            line(f"weekend-{DAYS.index(first)}-{DAYS.index(last)}", found)
    line("twelve", [r for r, h in hours.items() if known(r) and h["_preferred"][0] in "hK"])
    for digits in "0", "3":
        line(f"digits-{digits}", [c for c, f in fractions.items() if c in CURRENCIES and f["_digits"] == digits])
    assert all(f["_digits"] in "023" for c, f in fractions.items() if c in CURRENCIES)
    return "\n".join(out) + "\n"


def matching(bases, regions):
    """How to find a language for somebody: what a tag without a script means, which regions share one form, near relatives."""
    out = []
    scripts = {}
    for tag, full in LIKELY.items():
        language, script, region, _ = split_tag(tag)
        if region and not script and language != "und" and split_tag(full)[1] != usual_script(language):
            scripts.setdefault((language, split_tag(full)[1]), []).append(region)
    many = {base.split("-")[0] for base in bases if "-" in base}
    for (language, script), found in sorted(scripts.items()):
        if language in many:
            out.append(f"script {language}-{script} {' '.join(sorted(found))}")
    for base in sorted(bases):
        language, script, _, _ = split_tag(base)
        out.append(f"usual {language}-{script or usual_script(language)}-{usual_region(base)}")
    above = {}
    for tag, parent in PARENTS.items():
        language, script, region, _ = split_tag(tag)
        if region and split_tag(parent)[2]:
            above.setdefault(parent, []).append(tag.rsplit("-", 1)[1])
    for parent, found in sorted(above.items()):
        out.append(f"parent {parent} {' '.join(sorted(found))}")
    # Those who write Nynorsk read Bokmål every day, and those who write Cantonese read Chinese. CLDR says so too, but with
    # numbers that others have who shouldn't be here. Serbians read both of their scripts.
    near = {"nb": ["nn"], "no": ["nn"], "zh-Hant": ["yue"], "sr": ["sr-Latn"], "sr-Latn": ["sr"]}
    languages = {base.split("-")[0] for base in bases}
    for pair in read("cldr-core/supplemental/languageMatching.json")["supplemental"]["languageMatching"]["written-new"]["languageMatch"]:
        if re.search(r"[-_*$]", pair["_desired"]) or pair["_supported"] not in languages:
            continue
        # These read each other's language without trouble. Others would be asked to read the language of a neighbor.
        if int(pair["_distance"]) < 8:
            near.setdefault(pair["_supported"], []).append(pair["_desired"])
            if pair.get("_oneway") != "true" and pair["_desired"] in languages:
                near.setdefault(pair["_desired"], []).append(pair["_supported"])
    for old, new in supplemental("aliases")["metadata"]["alias"]["languageAlias"].items():
        if re.fullmatch("[a-z]{2}", old) and new["_replacement"] in languages or old == "sh":
            out.append(f"old {old} {new['_replacement']}")
    for language, found in sorted(near.items()):
        out.append(f"near {language} {' '.join(sorted(set(found)))}")
    return "\n".join(out) + "\n"


def main():
    folder = CLDR / "cldr-dates-full/main"
    tags = sorted(p.name for p in folder.iterdir() if COVERAGE.get(p.name) in ("modern", "moderate") and p.name != "und"
                  # Its data comes from French wherever there is none, "il y a 1 minutes", and ICU doesn't have it either.
                  and p.name.split("-")[0] != "ht")
    bases, regions = {}, {}
    for tag in tags:
        language, script, region, rest = split_tag(tag)
        if rest:
            continue  # Older ways to write, such as el-polyton.
        script = script or usual_script(language, region)
        base = language if script == usual_script(language) else f"{language}-{script}"
        if region:
            regions.setdefault(base, {})[region] = tag
        else:
            bases.setdefault(base, tag)
    out = []
    for base, tag in sorted(bases.items()):
        table = Table(tag)
        out.append(f"={base}")
        out += filter(None, lines(table))
        tables, done = {None: table}, {}
        own = regions.get(base, {})

        def parent(region):
            above = PARENTS.get(own[region])
            above = split_tag(above)[2] if above else None
            return above if above in own else None

        def depth(region):
            return 0 if region is None else 1 + depth(parent(region))

        groups = {}
        for region in sorted(own, key=lambda r: (depth(r), r)):
            tables[region] = Table(own[region])
            above = parent(region)
            groups.setdefault((above, tuple(difference(tables[region], tables[above]))), []).append(region)
        # A region that isn't listed gets what is usual in the world, so where that is another one, those like the language are listed.
        if "001" in own and usual_region(tag) not in own:
            groups.setdefault((None, ()), []).append(usual_region(tag))
        for (above, changes), names in groups.items():
            if changes or above or "001" in own:
                out.append(f"@{' '.join(names)}{'<' + above if above else ''}")
                out += changes
    text = "\n".join(out) + "\n"
    (OUT / "cldr.txt").write_text(text, encoding="utf-8")
    # What the checker needs of it, which would have all of it in it otherwise.
    forms = [line for line in text.splitlines(keepends=True) if line[0] in "=@pok"]
    (OUT / "forms.txt").write_text("".join(forms), encoding="utf-8")
    print(len(bases), "languages,", len(text.encode()), "bytes")
    (OUT / "names.txt").write_text(own_names(bases, regions), encoding="utf-8")
    (OUT / "english.txt").write_text(english_names(bases, regions), encoding="utf-8")
    (OUT / "shared.txt").write_text(shared(), encoding="utf-8")
    (OUT / "matching.txt").write_text(matching(bases, regions), encoding="utf-8")


main()
