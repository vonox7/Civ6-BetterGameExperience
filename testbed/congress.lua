-- Everything the World Congress answers through Lua, for every player id, one value a line, in a fixed order. Run in InGame in every game of a
-- match at the same moment. Lines `core ...` must be equal everywhere: a different one is a desync. `screen` is what the local player is shown.
local out = {}
local function dump(path, value, depth)
    if type(value) ~= 'table' then out[#out + 1] = '@' .. path .. ' = ' .. tostring(value) return end
    local keys = {}
    for k in pairs(value) do keys[#keys + 1] = k end
    table.sort(keys, function(a, b)
        if type(a) == type(b) and (type(a) == 'number' or type(a) == 'string') then return a < b end
        return tostring(a) < tostring(b)
    end)
    if #keys == 0 then out[#out + 1] = '@' .. path .. ' = {}' end
    if depth < 9 then for _, k in ipairs(keys) do dump(path .. '.' .. tostring(k), value[k], depth + 1) end end
end
local wc = Game.GetWorldCongress()
local function ask(path, method, ...)
    local ok, value = pcall(wc[method], wc, ...)
    if ok then dump(path, value, 0) else out[#out + 1] = '@' .. path .. ' error' end
    return ok and value or nil
end
out[1] = '@core turn = ' .. Game.GetCurrentGameTurn()
ask('core meeting', 'GetMeetingStatus')
for id = 0, 63 do
    local p = Players[id]
    if p and p:IsMajor() and p:WasEverAlive() then
        out[#out + 1] = '@core player ' .. id .. ' alive ' .. tostring(p:IsAlive()) .. ' human ' .. tostring(p:IsHuman()) .. ' favor ' .. tostring(p:GetFavor())
        ask('core resolutions(' .. id .. ')', 'GetResolutions', id)
        ask('core proposals(' .. id .. ')', 'GetProposals', id)
        ask('core emergencies(' .. id .. ')', 'GetEmergencies', id)
        ask('core review(' .. id .. ')', 'GetReview', id)
        ask('core cost(' .. id .. ')', 'GetVotesandFavorCost', id)
    end
end
for row in GameInfo.Resolutions() do ask('core previous(' .. row.ResolutionType .. ')', 'GetPreviousVotesOnResolution', row.Hash) end
local me = Game.GetLocalPlayer()
out[#out + 1] = '@screen player = ' .. tostring(me)
if me and me >= 0 then
    for i, r in pairs(wc:GetResolutions(me) or {}) do
        if type(r) == 'table' then
            local row, n = GameInfo.Resolutions[r.Type], 0
            for _ in pairs(r.PossibleTargets or {}) do n = n + 1 end
            out[#out + 1] = '@screen resolution ' .. tostring(i) .. ' ' .. (row and row.ResolutionType or tostring(r.Type)) .. ' targets ' .. n
        end
    end
end
print(table.concat(out, '\n'))
