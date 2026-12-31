"""What the script engine of the game answers on each machine for the same calculations: special values, rounding, the math library, text.

    CIV_SEATS=a,w python3 testbed/tools/lua_math.py       starts the games, in the main menu only; a line for every answer that differs
"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parents[1]))
import civ

PRE = """
local z, r = 0, {}
local n, inf = z/z, 1/z
local function add(k, f) local ok, v = pcall(f) r[#r+1] = '@' .. k .. ' = ' .. (ok and tostring(v) or 'error') end
local function yes(v) return v and 'yes' or 'no' end
local function kind(v) if type(v) ~= 'number' then return tostring(v) end local s = string.format('%.17g', v):lower()
    if s:find('nan') or s:find('ind') then return 'NaN' elseif s:find('inf') then return v > 0 and 'inf' or '-inf' end return s end
"""
SPECIAL = PRE + """
local vals = {n=n, inf=inf, ninf=-inf, zero=0, one=1, nzero=-1/inf, big=1e300, frac=0.1+0.2}
for ka, a in pairs{ONLY=vals.ONLY} do for kb, b in pairs(vals) do
    local id = ka .. ',' .. kb
    add('lt ' .. id, function() return yes(a < b) end) add('le ' .. id, function() return yes(a <= b) end)
    add('eq ' .. id, function() return yes(a == b) end) add('ne ' .. id, function() return yes(a ~= b) end)
    add('not lt ' .. id, function() return yes(not (a < b)) end)
    add('rawequal ' .. id, function() return yes(rawequal(a, b)) end)
    add('max ' .. id, function() return kind(math.max(a, b)) end) add('min ' .. id, function() return kind(math.min(a, b)) end)
    add('mod ' .. id, function() return kind(a % b) end) add('fmod ' .. id, function() return kind(math.fmod(a, b)) end)
    add('pow ' .. id, function() return kind(a ^ b) end) add('atan2 ' .. id, function() return kind(math.atan2(a, b)) end)
    if ka ~= 'big' and ka ~= 'inf' and kb ~= 'inf' and kb ~= 'big' and ka ~= 'ninf' then
        add('for ' .. id, function() local c = 0 for i = a, b do c = c + 1 if c > 5 then break end end return c end) end
end
    for _, f in ipairs{'floor','ceil','abs','sqrt','exp','log','log10','sin','cos'} do add(f .. ' ' .. ka, function() return kind(math[f](a)) end) end
    if a == 1 or a == 0 or a > 2 and a < 1/0 and a ~= z/z and ka ~= 'n' then add('key ' .. ka, function() local t = {} t[a] = 1 return yes(t[a]) end) end
    add('lt string ' .. ka, function() return yes(a < 5) .. yes(5 < a) .. yes(a <= 5) .. yes(a == 5) .. yes(a >= 5) end)
    for _, f in ipairs{'%d', '%i', '%5.2f', '%.0f', '%g', '%x', '%s'} do add('format ' .. f .. ' ' .. ka, function() return string.format(f, a) end) end
    add('tostring ' .. ka, function() return tostring(a) end)
end
print((table.concat(r, '\\n'):gsub('%%', '$')))  -- The tuner on Windows reads % as a format and hangs.
"""
REST = PRE + """
-- Never sort a list with NaN here: on Windows, where every comparison with NaN is true, the sort does not end and the game hangs.
add('sort ties', function() local t = {} for i = 1, 40 do t[i] = {i % 5, i} end table.sort(t, function(a, b) return a[1] < b[1] end) for i = 1, 40 do t[i] = t[i][2] end return table.concat(t, ' ') end)
for _, v in ipairs{0.5, 1.5, 2.5, 0.125, 0.375, 2.675, 1e15, 1e16, 123456789012, -0.5} do
    for _, f in ipairs{'%.0f', '%.1f', '%.2f', '%.3f', '%.14g', '%e', '%d'} do add('format ' .. f .. ' ' .. string.format('%.6f', v), function() return string.format(f, v) end) end
    add('tostring ' .. string.format('%.6f', v), function() return tostring(v) end) add('concat ' .. string.format('%.6f', v), function() return v .. '' end)
end
for _, s in ipairs{'0x10', '1e2', ' 5 ', '5.', '.5', 'nan', 'inf', '1e400', '', '0x', '1_0'} do add('tonumber ' .. s, function() return kind(tonumber(s)) end) end
add('order of keys', function() local t, o = {}, {} for _, k in ipairs{'Food','Production','Gold','x','y','abc','PlayerID','City','a1','a2','a3','a4'} do t[k] = 1 end for k in pairs(t) do o[#o+1] = k end return table.concat(o, ' ') end)
add('order of numbers', function() local t, o = {}, {} for _, k in ipairs{100, 7, 3.5, 2, -1, 1000, 65536, 0, 1, 12} do t[k] = 1 end for k in pairs(t) do o[#o+1] = k end return table.concat(o, ' ') end)
print((table.concat(r, '\\n'):gsub('%%', '$')))  -- The tuner on Windows reads % as a format and hangs.
"""
# The bits of each answer go into a checksum of blocks of 100 inputs; the first differing inputs are then asked for one by one.
LIBRARY = PRE + """
local F = {exp=math.exp, log=math.log, log10=math.log10, sqrt=math.sqrt, sin=math.sin, cos=math.cos, tan=math.tan, atan=math.atan, asin=function(x) return math.asin(x/1000) end,
    pow=function(x) return x ^ 1.37 end, pow2=function(x) return 1.07 ^ x end, half=function(x) return x ^ 0.5 end, atan2=function(x) return math.atan2(x, 3) end, mod=function(x) return x % 0.7 end, div=function(x) return x / 3 end}
local NAME, FROM, TO = 'NAME_', FROM_, TO_
local h, f = 5381, F[NAME]
for i = FROM, TO do
    local x = i * 0.0371 + 0.013
    local s = string.format('%.17g', f(x))
    if TO - FROM < 100 then r[#r+1] = '@' .. string.format('%.17g', x) .. ' = ' .. s end
    for k = 1, #s do h = (h * 33 + s:byte(k)) % 4294967296 end
end
if TO - FROM >= 100 then r[1] = '@' .. string.format('%.0f', h) end
print(table.concat(r, '\\n'))
"""


def ask(code):
    return civ.both(lambda p: civ.marked(p.lua("MainMenu", code, 20)))


def library(name, first, last): return LIBRARY.replace("NAME_", name).replace("FROM_", str(first)).replace("TO_", str(last))


def main():
    civ.start()
    functions = "exp log log10 sqrt sin cos tan atan asin pow pow2 half atan2 mod div".split()
    if sys.argv[1:]: return compare(sys.argv[1:])
    names = [p.name for p in civ.ALL]
    answers = [{} for _ in civ.ALL]
    for value in ("one", "zero", "nzero", "frac", "big", "inf", "ninf", "n", None):
        print("asking", value or "the rest", flush=True)
        for have, lines in zip(answers, ask("do " + (SPECIAL.replace("ONLY", value) if value else REST) + " end")): have.update(l.split(" = ", 1) for l in lines)
    print("answers", *map(len, answers))
    for key in sorted(answers[0]):
        v = [a.get(key) for a in answers]
        if len(set(v)) > 1: print(f"{key}: " + ", ".join(f"{n} {x}" for n, x in zip(names, v)))
    compare(functions)


def compare(functions):
    """Each with 20000 inputs, bit by bit."""
    for f in functions:
        blocks = [(i, i + 499) for i in range(0, 20000, 500)]
        bad = [b for b in blocks if len({tuple(x) for x in ask("do " + library(f, *b) + " end")}) > 1]
        found, first = 0, ""
        for lo, hi in bad[:4]:
            for at in range(lo, hi, 100):
                got = ask("do " + library(f, at, at + 99) + " end")
                for lines in zip(*got):
                    if len(set(lines)) > 1: found += 1; first = first or " | ".join(lines)
        print(f"{f}: {len(bad)} of {len(blocks)} blocks of 500 inputs differ" + (f", {found} inputs in the first {min(4, len(bad))}, such as {first}" if bad else ""), flush=True)


if __name__ == "__main__": main()
