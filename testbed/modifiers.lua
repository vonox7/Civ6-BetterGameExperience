-- Every modifier of the game (effects of policies, wonders, resolutions of the World Congress...) with those it applies to, one a line.
-- Run in every game of a match at the same moment. The game's own check calls a different list "DynamicModifier ... m_Subjects".
local out = {}
for _, id in ipairs(GameEffects.GetModifiers()) do
    local def, subjects = GameEffects.GetModifierDefinition(id), {}
    for _, s in ipairs(GameEffects.GetModifierSubjects(id) or {}) do subjects[#subjects + 1] = tostring(GameEffects.GetObjectName(s)) .. '/' .. tostring(GameEffects.GetObjectsPlayerId(s)) end
    table.sort(subjects)
    local owner = GameEffects.GetModifierOwner(id)
    out[#out + 1] = '@' .. id .. ' ' .. tostring(def and def.Id) .. ' of ' .. tostring(GameEffects.GetObjectName(owner)) .. '/' .. tostring(GameEffects.GetObjectsPlayerId(owner))
        .. ' active ' .. tostring(GameEffects.GetModifierActive(id)) .. ' for ' .. table.concat(subjects, ',')
end
print(table.concat(out, '\n'))
