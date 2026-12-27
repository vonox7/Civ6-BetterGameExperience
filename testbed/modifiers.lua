-- Every modifier of the game (effects of policies, wonders, resolutions of the World Congress...) with those it applies to, one a line.
-- Run in every game of a match at the same moment. The game's own check calls a different list "DynamicModifier ... m_Subjects".
local out = {}
local function ask(f, ...) local ok, v = pcall(f, ...) if ok and v ~= nil then return tostring(v) end return '-' end
local function who(o) return ask(GameEffects.GetObjectType, o) .. ' ' .. ask(GameEffects.GetObjectString, o) .. ' ' .. ask(GameEffects.GetObjectName, o) end
for _, id in ipairs(GameEffects.GetModifiers()) do
    local def, subjects = GameEffects.GetModifierDefinition(id), {}
    for _, s in ipairs(GameEffects.GetModifierSubjects(id) or {}) do subjects[#subjects + 1] = who(s) end
    table.sort(subjects)
    out[#out + 1] = '@' .. tostring(id) .. ' ' .. tostring(def and def.Id) .. ' of ' .. who(GameEffects.GetModifierOwner(id)) .. ' active ' .. ask(GameEffects.GetModifierActive, id)
        .. ' for ' .. #subjects .. ': ' .. table.concat(subjects, ', ')
end
print(table.concat(out, '\n'))
