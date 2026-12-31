-- The game state both players must agree on, one line per item, in a fixed order. Run in InGame on both
-- games at the same moment of the turn: any different line is a desync.
-- Eight decimals: the values are fractions of 256 or so, exact with that many. With fewer, a tie is rounded up by Windows and to even by the Mac.
local out = {}
local function add(...) out[#out + 1] = '@' .. table.concat({...}, ' ') end
add('turn', Game.GetCurrentGameTurn())
for id = 0, 63 do
    local p = Players[id]
    if p and p:IsAlive() then
        local t, r, c = p:GetTreasury(), p:GetReligion(), p:GetCulture()
        add('player', id, 'gold', string.format('%.8f', t:GetGoldBalance()), 'faith', string.format('%.8f', r:GetFaithBalance()),
            'tech', p:GetTechs():GetResearchingTech(), 'civic', c:GetProgressingCivic())
        local rows = {}
        for _, x in p:GetCities():Members() do
            rows[#rows + 1] = string.format('city %d id %d at %d,%d pop %d food %.8f making %d', id, x:GetID(), x:GetX(), x:GetY(),
                x:GetPopulation(), x:GetGrowth():GetFood(), x:GetBuildQueue():GetCurrentProductionTypeHash())
        end
        for _, x in p:GetUnits():Members() do
            rows[#rows + 1] = string.format('unit %d id %d type %d at %d,%d damage %d moves %.8f', id, x:GetID(), x:GetType(), x:GetX(), x:GetY(),
                x:GetDamage(), x:GetMovesRemaining())
        end
        table.sort(rows)
        for _, row in ipairs(rows) do add(row) end
    end
end
local plots = 0
for i = 0, Map.GetPlotCount() - 1 do
    local plot = Map.GetPlotByIndex(i)
    plots = (plots * 31 + (plot:GetImprovementType() + 2) * 7 + (plot:GetFeatureType() + 2) * 131 + (plot:GetOwner() + 2)
             + (plot:GetResourceType() + 2) * 1009) % 4294967296
end
add('plots', string.format('%.0f', plots))
print(table.concat(out, '\n'))
