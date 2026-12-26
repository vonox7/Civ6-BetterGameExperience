-- A simple player, run in the InGame state once per turn: gives the orders a person would give through
-- the interface, so that they travel over the network. It plays to exercise the game, not to win.
-- Choices are random on purpose; the seed TB_seed makes a run repeatable.
local me = Game.GetLocalPlayer()
local player = Players[me]
local turn = Game.GetCurrentGameTurn()
TB = TB or {}
if not TB.seeded then math.randomseed((TB_seed or 1) * 1000 + me) TB.seeded = true end
local function any(list) return #list > 0 and list[math.random(#list)] or nil end
local done = {}
local function note(what) done[what] = (done[what] or 0) + 1 end
local function try(what, f) local ok, e = pcall(f) if not ok then print('@error ' .. what .. ': ' .. tostring(e)) end end

try('research', function()
    local techs = player:GetTechs()
    if techs:GetResearchingTech() == -1 then
        local open = {}
        for row in GameInfo.Technologies() do if techs:CanResearch(row.Index) then open[#open + 1] = row.Hash end end
        local pick = any(open)
        if pick then
            UI.RequestPlayerOperation(me, PlayerOperations.RESEARCH, {
                [PlayerOperations.PARAM_TECH_TYPE] = pick,
                [PlayerOperations.PARAM_INSERT_MODE] = PlayerOperations.VALUE_EXCLUSIVE})
            note('research')
        end
    end
end)

try('civic', function()
    local culture = player:GetCulture()
    if culture:GetProgressingCivic() == -1 then
        local open = {}
        for row in GameInfo.Civics() do if culture:CanProgress(row.Index) then open[#open + 1] = row.Hash end end
        local pick = any(open)
        if pick then
            UI.RequestPlayerOperation(me, PlayerOperations.PROGRESS_CIVIC, {
                [PlayerOperations.PARAM_CIVIC_TYPE] = pick,
                [PlayerOperations.PARAM_INSERT_MODE] = PlayerOperations.VALUE_EXCLUSIVE})
            note('civic')
        end
    end
end)

local function order(op, p) UI.RequestPlayerOperation(me, op, p) end

try('pantheon', function()
    local religion = player:GetReligion()
    if religion:GetPantheon() < 0 and religion:CanCreatePantheon() then
        local open = {}
        for row in GameInfo.Beliefs() do
            if row.BeliefClassType == 'BELIEF_CLASS_PANTHEON' and not Game.GetReligion():IsInSomePantheon(row.Index)
               and not Game.GetReligion():IsInSomeReligion(row.Index) then open[#open + 1] = row.Hash end
        end
        local pick = any(open)
        if pick then
            order(PlayerOperations.FOUND_PANTHEON, {[PlayerOperations.PARAM_BELIEF_TYPE] = pick,
                                                   [PlayerOperations.PARAM_INSERT_MODE] = PlayerOperations.VALUE_EXCLUSIVE})
            note('pantheon')
        end
    end
end)

try('policies', function()
    local culture = player:GetCulture()
    if not (culture:CivicCompletedThisTurn() or culture:GetNumPolicySlotsOpen() > 0) or culture:PolicyChangeMade() then return end
    local clear, add, used = {}, {}, {}
    for i = 0, culture:GetNumPolicySlots() - 1 do
        local slot, open = GameInfo.GovernmentSlots[culture:GetSlotType(i)].GovernmentSlotType, {}
        for row in GameInfo.Policies() do
            if not used[row.Hash] and culture:IsPolicyUnlocked(row.Hash) and not culture:IsPolicyObsolete(row.Hash)
               and (row.GovernmentSlotType == slot or slot == 'SLOT_WILDCARD') then open[#open + 1] = row.Hash end
        end
        clear[#clear + 1] = i
        local pick = any(open)
        if pick then add[i] = pick used[pick] = true end
    end
    if next(add) then culture:RequestPolicyChanges(clear, add) note('policies') end
end)

try('government', function()
    local culture = player:GetCulture()
    if culture:CanChangeGovernmentAtAll() and not culture:GovernmentChangeMade()
       and (culture:GetCurrentGovernment() == -1 or culture:CivicCompletedThisTurn()) then
        local open = {}
        for row in GameInfo.Governments() do
            if culture:IsGovernmentUnlocked(row.Hash) and row.Index ~= culture:GetCurrentGovernment() then open[#open + 1] = row.Hash end
        end
        local pick = any(open)
        if pick and culture:RequestChangeGovernment(pick) then note('government') end
    end
end)

try('envoys', function()
    local influence = player:GetInfluence()
    if influence:CanGiveInfluence() then
        for _ = 1, influence:GetTokensToGive() do
            local open = {}
            for _, id in ipairs(PlayerManager.GetAliveMinorIDs()) do
                if influence:CanGiveTokensToPlayer(id) then open[#open + 1] = id end
            end
            local pick = any(open)
            if pick then order(PlayerOperations.GIVE_INFLUENCE_TOKEN, {[PlayerOperations.PARAM_PLAYER_ONE] = pick}) note('envoy') end
        end
    end
end)

try('governors', function()
    local governors = player:GetGovernors()
    if governors:CanAppoint() then
        local open = {}
        for row in GameInfo.Governors() do
            if not governors:HasGovernor(row.Hash) and governors:CanEverAppointGovernor(row.Hash) then open[#open + 1] = row.Index end
        end
        local pick = any(open)
        if pick then order(PlayerOperations.APPOINT_GOVERNOR, {[PlayerOperations.PARAM_GOVERNOR_TYPE] = pick}) note('appoint') end
    end
    local has, list = governors:GetGovernorList()
    for _, governor in ipairs(has and list or {}) do
        if not governor:GetAssignedCity() then
            local open = {}
            for _, city in player:GetCities():Members() do open[#open + 1] = city end
            local city = any(open)
            if city then
                order(PlayerOperations.ASSIGN_GOVERNOR, {[PlayerOperations.PARAM_GOVERNOR_TYPE] = governor:GetType(),
                    [PlayerOperations.PARAM_PLAYER_ONE] = me, [PlayerOperations.PARAM_CITY_DEST] = city:GetID()})
                note('assign')
            end
        end
    end
end)

try('production', function()
    for _, city in player:GetCities():Members() do
        local queue = city:GetBuildQueue()
        if queue:GetCurrentProductionTypeHash() == 0 then
            local open = {}
            local function add(info, param, hash, weight)
                if queue:CanProduce(hash, true) then
                    local p = {[param] = hash}
                    if CityManager.CanStartOperation(city, CityOperationTypes.BUILD, p, false) then
                        for _ = 1, weight do open[#open + 1] = p end
                    end
                end
            end
            for row in GameInfo.Units() do
                add(row, CityOperationTypes.PARAM_UNIT_TYPE, row.Hash, row.FoundCity and 3 or 1)
            end
            for row in GameInfo.Buildings() do
                if not row.IsWonder then add(row, CityOperationTypes.PARAM_BUILDING_TYPE, row.Hash, 2) end
            end
            for row in GameInfo.Districts() do
                local p = {[CityOperationTypes.PARAM_DISTRICT_TYPE] = row.Hash}
                if queue:CanProduce(row.Hash, true) then
                    local plots = CityManager.GetOperationTargets(city, CityOperationTypes.BUILD, p)
                    local pick = plots and plots[CityOperationResults.PLOTS] and any(plots[CityOperationResults.PLOTS])
                    if pick then
                        local plot = Map.GetPlotByIndex(pick)
                        p[CityOperationTypes.PARAM_X], p[CityOperationTypes.PARAM_Y] = plot:GetX(), plot:GetY()
                        open[#open + 1] = p open[#open + 1] = p
                    end
                end
            end
            local pick = any(open)
            if pick then
                pick[CityOperationTypes.PARAM_INSERT_MODE] = CityOperationTypes.VALUE_EXCLUSIVE
                CityManager.RequestOperation(city, CityOperationTypes.BUILD, pick)
                note('production')
            end
        end
    end
end)

local function unit_order(unit)
    local info = GameInfo.Units[unit:GetType()]
    local function start(op, p)
        if UnitManager.CanStartOperation(unit, op, nil, p or {}) then
            UnitManager.RequestOperation(unit, op, p or {})
            return true
        end
    end
    if info.FoundCity and math.random(4) > 1 and start(UnitOperationTypes.FOUND_CITY) then return 'city' end
    if info.MakeTradeRoute then
        local open = {}
        for _, owner in ipairs(PlayerManager.GetAliveIDs()) do
            for _, city in Players[owner]:GetCities():Members() do
                local p = {[UnitOperationTypes.PARAM_X0] = city:GetX(), [UnitOperationTypes.PARAM_Y0] = city:GetY(),
                           [UnitOperationTypes.PARAM_X1] = unit:GetX(), [UnitOperationTypes.PARAM_Y1] = unit:GetY()}
                if UnitManager.CanStartOperation(unit, UnitOperationTypes.MAKE_TRADE_ROUTE, nil, p) then open[#open + 1] = p end
            end
        end
        local pick = any(open)
        if pick then UnitManager.RequestOperation(unit, UnitOperationTypes.MAKE_TRADE_ROUTE, pick) return 'trade' end
    end
    if (unit:GetBuildCharges() or 0) > 0 then
        local ok, r = UnitManager.CanStartOperation(unit, UnitOperationTypes.BUILD_IMPROVEMENT, nil, true)
        local pick = ok and r and r[UnitOperationResults.IMPROVEMENTS] and any(r[UnitOperationResults.IMPROVEMENTS])
        local row = pick and GameInfo.Improvements[pick]
        if row then
            UnitManager.RequestOperation(unit, UnitOperationTypes.BUILD_IMPROVEMENT, {
                [UnitOperationTypes.PARAM_X] = unit:GetX(), [UnitOperationTypes.PARAM_Y] = unit:GetY(),
                [UnitOperationTypes.PARAM_IMPROVEMENT_TYPE] = row.Hash})
            return 'improvement'
        end
    end
    -- Attack a neighbour when at war (barbarians always are), else walk.
    for d = 0, DirectionTypes.NUM_DIRECTION_TYPES - 1 do
        local plot = Map.GetAdjacentPlot(unit:GetX(), unit:GetY(), d)
        if plot and (info.Combat or 0) > 0 then
            for _, other in ipairs(Units.GetUnitsInPlot(plot) or {}) do
                if other:GetOwner() ~= me and player:GetDiplomacy():IsAtWarWith(other:GetOwner()) then
                    local p = {[UnitOperationTypes.PARAM_X] = plot:GetX(), [UnitOperationTypes.PARAM_Y] = plot:GetY(),
                               [UnitOperationTypes.PARAM_MODIFIERS] = UnitOperationMoveModifiers.ATTACK}
                    if start(UnitOperationTypes.MOVE_TO, p) then return 'attack' end
                end
            end
        end
    end
    local reach = UnitManager.GetReachableMovement(unit)
    if reach and #reach > 0 and math.random(5) > 1 then
        local plot = Map.GetPlotByIndex(any(reach))
        if start(UnitOperationTypes.MOVE_TO, {[UnitOperationTypes.PARAM_X] = plot:GetX(),
                                              [UnitOperationTypes.PARAM_Y] = plot:GetY()}) then return 'move' end
    end
    if start(UnitOperationTypes.FORTIFY) then return 'fortify' end
    if start(UnitOperationTypes.SKIP_TURN) then return 'skip' end
end

try('units', function()
    for _, unit in player:GetUnits():Members() do
        if unit:GetMovesRemaining() > 0 then
            local what
            try('unit', function() what = unit_order(unit) end)
            if what then note(what) end
        end
    end
end)

local out = {}
for k, v in pairs(done) do out[#out + 1] = k .. '=' .. v end
table.sort(out)
print('@turn ' .. turn .. ' cities=' .. player:GetCities():GetCount() .. ' units=' .. player:GetUnits():GetCount()
      .. ' orders: ' .. table.concat(out, ' '))
