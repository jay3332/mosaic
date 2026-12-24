// Asks ICU, which Node has inside, for the texts that tests/icu.rs compares: one line `key<tab>text` for each, after a line with
// the language and region. Tags come on standard input.
const day = (y, m, d, h = 0, min = 0, s = 0) => new Date(Date.UTC(y, m - 1, d, h, min, s));
const numbers = ["0", "1", "-1234.5", "12345678.912", "0.25", "1000", "10000"];
const counts = ["0", "1", "2", "3", "5", "11", "21", "100", "1000000", "1.5", "1.0"];
const compact = ["999", "1234", "15600", "123456", "999999", "1234567", "98765432", "1234567890", "5000000000000"];
const units = {
  km: "kilometer", kg: "kilogram", c: "celsius", l: "liter", mb: "megabyte", kmh: "kilometer-per-hour", ft: "foot", mi: "mile",
  deg: "degree", gb: "gigabyte",
};
const styles = [
  { dateStyle: "short" }, { dateStyle: "medium" }, { dateStyle: "long" }, { dateStyle: "full" }, { month: "long", day: "numeric" },
  { month: "short", day: "numeric" }, { weekday: "long", month: "long", day: "numeric" },
  { weekday: "short", month: "short", day: "numeric" }, { year: "numeric", month: "long" }, { year: "numeric", month: "short" },
  { year: "numeric" },
];
const out = [];
for (const tag of require("fs").readFileSync(0, "utf8").split("\n").filter(Boolean)) {
  const say = (key, text) => out.push(key + "\t" + text);
  out.push("=" + tag);
  const number = new Intl.NumberFormat(tag);
  for (const n of numbers) say("number " + n, number.format(n));
  say("percent 0.456", new Intl.NumberFormat(tag, { style: "percent", maximumFractionDigits: 3 }).format("0.456"));
  say("percent -0.05", new Intl.NumberFormat(tag, { style: "percent" }).format("-0.05"));
  for (const code of ["EUR", "USD", "JPY", "CHF", "INR", "KWD"]) {
    const money = new Intl.NumberFormat(tag, { style: "currency", currency: code });
    const digits = money.resolvedOptions().maximumFractionDigits;
    for (const n of [5, -1234567]) say(`money ${n.toFixed(digits)} ${code}`, money.format(n));
  }
  const short = new Intl.NumberFormat(tag, { notation: "compact" });
  for (const n of compact) say("compact " + n, short.format(n));
  const plural = new Intl.PluralRules(tag);
  const one = new Intl.PluralRules(tag, { minimumFractionDigits: 1 });
  for (const n of counts) say("form " + n, (n.endsWith(".0") ? one : plural).select(Number(n)));
  const places = new Intl.PluralRules(tag, { type: "ordinal" });
  for (const n of ["1", "2", "3", "4", "8", "11", "21", "100"]) say("place " + n, places.select(Number(n)));
  const c = { timeZone: "UTC", calendar: "gregory" };
  styles.forEach((style, i) => {
    const f = new Intl.DateTimeFormat(tag, { ...style, ...c });
    const say2 = (key, a, b) => say(`${key} ${i}`, f.formatRange(a, b));
    say("date " + i, f.format(day(2026, 12, 24)));
    say("date2 " + i, f.format(day(2027, 5, 3)));
    say2("day", day(2026, 12, 24), day(2026, 12, 26));
    say2("month", day(2026, 9, 3), day(2026, 11, 14));
    say2("year", day(2026, 12, 24), day(2027, 1, 6));
  });
  const time = new Intl.DateTimeFormat(tag, { timeStyle: "short", ...c });
  const seconds = new Intl.DateTimeFormat(tag, { timeStyle: "medium", ...c });
  for (const [h, m, s] of [[0, 5, 9], [6, 0, 0], [11, 30, 0], [12, 0, 0], [18, 5, 59]]) {
    say(`time ${h}:${m}:${s}`, time.format(day(2026, 12, 24, h, m, s)));
    say(`seconds ${h}:${m}:${s}`, seconds.format(day(2026, 12, 24, h, m, s)));
  }
  const times = new Intl.DateTimeFormat(tag, { hour: "numeric", minute: "2-digit", ...c });
  say("times 9:0:0 11:30:0", times.formatRange(day(2026, 12, 24, 9), day(2026, 12, 24, 11, 30)));
  say("times 9:0:0 18:5:0", times.formatRange(day(2026, 12, 24, 9), day(2026, 12, 24, 18, 5)));
  ["short", "medium", "long", "full"].forEach((style, i) => {
    const f = new Intl.DateTimeFormat(tag, { dateStyle: style, timeStyle: "short", ...c });
    say(`moment ${i}`, f.format(day(2026, 12, 24, 18, 5)));
  });
  for (const width of ["long", "short", "narrow"]) {
    const f = new Intl.DateTimeFormat(tag, { weekday: width, ...c });
    for (let i = 0; i < 7; i++) say(`weekday ${i} ${width}`, f.format(day(2026, 12, 21 + i)));
    if (width === "narrow") continue;
    const m = new Intl.DateTimeFormat(tag, { month: width, ...c });
    for (let i = 1; i < 13; i++) say(`name ${i} ${width}`, m.format(day(2026, i, 1)));
    const ago = new Intl.RelativeTimeFormat(tag, { style: width });
    const auto = new Intl.RelativeTimeFormat(tag, { style: width, numeric: "auto" });
    for (const unit of ["minute", "hour", "day", "week", "month", "year"]) {
      for (const n of [-1, 1, -3, 5]) say(`ago ${n} ${unit} ${width}`, ago.format(n, unit));
    }
    say(`now ${width}`, auto.format(0, "second"));
    for (const n of [-1, 0, 1]) say(`days ${n} ${width}`, auto.format(n, "day"));
    for (const [name, unit] of Object.entries(units)) {
      const f = new Intl.NumberFormat(tag, { style: "unit", unit, unitDisplay: width });
      for (const n of ["1", "2", "5", "-1234.5"]) say(`unit ${n} ${name} ${width}`, f.format(n));
    }
  }
  for (const type of ["conjunction", "disjunction"]) {
    const list = new Intl.ListFormat(tag, { type });
    for (const n of [2, 3, 4]) say(`list ${n} ${type}`, list.format(["A", "B", "C", "D"].slice(0, n)));
  }
  for (const style of ["long", "short", "narrow"]) {
    const list = new Intl.ListFormat(tag, { type: "unit", style });
    const unit = (n, unit) => new Intl.NumberFormat(tag, { style: "unit", unit, unitDisplay: style }).format(n);
    say(`duration ${style}`, list.format([unit(2, "day"), unit(1, "hour"), unit(5, "minute")]));
    say(`duration2 ${style}`, list.format([unit(1, "minute"), unit(12, "second")]));
  }
  const locale = new Intl.Locale(tag);
  // Node 22 has the older names.
  const week = locale.getWeekInfo?.() ?? locale.weekInfo;
  say("week", [week.firstDay, week.weekend[0], week.weekend.at(-1)].map((d) => d - 1).join(" "));
  say("hours", new Intl.DateTimeFormat(tag, { hour: "numeric" }).resolvedOptions().hourCycle);
  say("right", (locale.getTextInfo?.() ?? locale.textInfo).direction === "rtl");
}
process.stdout.write(out.join("\n") + "\n");
