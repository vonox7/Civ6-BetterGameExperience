-- A simple player, run in the InGame state once per turn: gives the orders a person would give through
-- the interface, so that they travel over the network. It plays to exercise the game, not to win.
-- Choices are random on purpose; the seed TB_seed makes a run repeatable.
-- More than bot.lua: pantheon, religion, policies, governments, envoys, governors, great people, promotions, purchases,
-- ranged attacks, trade routes, city strikes, wars and peace, deals between people. The last line shows what the rules made of it.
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
       and (culture:GetCurrentGovernment() == -1 or culture:CivicCompletedThisTurn() and math.random(8) == 1) then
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

try('governor_promotion', function()
    local governors = player:GetGovernors()
    if governors:GetGovernorPoints() <= governors:GetGovernorPointsSpent() then return end
    local open = {}
    for set in GameInfo.GovernorPromotionSets() do
        local g, p = GameInfo.Governors[set.GovernorType], GameInfo.GovernorPromotions[set.GovernorPromotion]
        if g and p and governors:HasGovernor(g.Hash) and governors:CanEarnPromotion(g.Hash, p.Hash) then open[#open + 1] = {g.Index, p.Index} end
    end
    local pick = any(open)
    if pick then order(PlayerOperations.PROMOTE_GOVERNOR, {[PlayerOperations.PARAM_GOVERNOR_TYPE] = pick[1], [PlayerOperations.PARAM_GOVERNOR_PROMOTION_TYPE] = pick[2]}) note('governor_promotion') end
end)

try('dedication', function()
    local eras = Game.GetEras()
    if (eras:GetPlayerNumAllowedCommemorations(me) or 0) <= 0 then return end
    local pick = any(eras:GetPlayerCommemorateChoices(me) or {})
    if pick then order(PlayerOperations.COMMEMORATE, {[PlayerOperations.PARAM_COMMEMORATION_TYPE] = pick}) note('dedication') end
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

try('religion', function()
    local religion, all = player:GetReligion(), Game.GetReligion()
    local function beliefs(class)
        local open = {}
        for row in GameInfo.Beliefs() do
            if (class and row.BeliefClassType == class or not class and row.BeliefClassType ~= 'BELIEF_CLASS_PANTHEON' and row.BeliefClassType ~= 'BELIEF_CLASS_FOLLOWER')
               and not all:IsInSomeReligion(row.Index) and not all:IsInSomePantheon(row.Index) then open[#open + 1] = row.Hash end
        end
        return any(open)
    end
    local function add(belief)
        if belief then order(PlayerOperations.ADD_BELIEF, {[PlayerOperations.PARAM_BELIEF_TYPE] = belief,
                                                           [PlayerOperations.PARAM_INSERT_MODE] = PlayerOperations.VALUE_EXCLUSIVE}) end
    end
    if religion:GetReligionTypeCreated() < 0 then
        -- The game asks for it once the prophet has been used.
        if NotificationManager.GetFirstEndTurnBlocking(me) ~= EndTurnBlockingTypes.ENDTURN_BLOCKING_RELIGION then return end
        local open = {}
        for row in GameInfo.Religions() do
            if not row.Pantheon and not row.RequiresCustomName and not all:HasBeenFounded(row.Index) then open[#open + 1] = row.Hash end
        end
        local pick = any(open)
        if not pick then return end
        order(PlayerOperations.FOUND_RELIGION, {[PlayerOperations.PARAM_INSERT_MODE] = PlayerOperations.VALUE_EXCLUSIVE,
                                                [PlayerOperations.PARAM_RELIGION_TYPE] = pick})
        add(beliefs('BELIEF_CLASS_FOLLOWER')) add(beliefs()) note('found_religion')
    elseif NotificationManager.GetFirstEndTurnBlocking(me) == EndTurnBlockingTypes.ENDTURN_BLOCKING_RELIGION then
        add(beliefs()) note('belief')
    end
end)

try('great', function()
    local people = Game.GetGreatPeople()
    for _, entry in ipairs(people:GetTimeline()) do
        if entry.Individual and not entry.Claimant and people:CanRecruitPerson(me, entry.Individual) then
            order(PlayerOperations.RECRUIT_GREAT_PERSON, {[PlayerOperations.PARAM_GREAT_PERSON_INDIVIDUAL_TYPE] = entry.Individual}) note('great')
        end
    end
end)

local people = {}  -- the other persons this one has met
for _, id in ipairs(PlayerManager.GetAliveMajorIDs()) do
    if id ~= me and Players[id]:IsHuman() and player:GetDiplomacy():HasMet(id) then people[#people + 1] = id end
end

-- TB_war: this turn the first person declares war on the others; TB_peace: offers them peace. Else a small deal now and then.
try('people', function()
    local function deal(id, fill)
        if DealManager.HasPendingDeal(me, id) then return end
        DealManager.ClearWorkingDeal(DealDirection.OUTGOING, me, id)
        local d = DealManager.GetWorkingDeal(DealDirection.OUTGOING, me, id)
        fill(d, id) d:Validate()
        DiplomacyManager.RequestSession(me, id, 'MAKE_DEAL')
        if d:GetItemCount() > 0 then DealManager.SendWorkingDeal(DealProposalAction.PROPOSED, me, id) TB_offered = true note('offer') end
    end
    for _, id in ipairs(people) do
        local war = player:GetDiplomacy():IsAtWarWith(id)
        if TB_war == turn and me < id and not war then
            order(PlayerOperations.DIPLOMACY_DECLARE_WAR, {[PlayerOperations.PARAM_PLAYER_ONE] = me, [PlayerOperations.PARAM_PLAYER_TWO] = id}) note('war')
        elseif TB_peace == turn and me < id and war then
            deal(id, function(d) local i = d:AddItemOfType(DealItemTypes.AGREEMENTS, me) if i then i:SetSubType(DealAgreementTypes.MAKE_PEACE) i:SetLocked(true) end end)
        elseif not war and turn % 4 == me % 4 then
            deal(id, function(d)
                local gold = math.floor(player:GetTreasury():GetGoldBalance() / 10)
                local give = gold > 0 and d:AddItemOfType(DealItemTypes.GOLD, me)
                if give then give:SetDuration(0) give:SetAmount(gold) end
                local theirs = DealManager.GetPossibleDealItems(id, me, DealItemTypes.RESOURCES, d) or {}
                local r = any(theirs)
                local get = r and (r.MaxAmount or 0) > 0 and d:AddItemOfType(DealItemTypes.RESOURCES, id)
                if get then get:SetValueType(r.ForType) get:SetAmount(1) get:SetDuration(30) end
            end)
        end
    end
end)

try('captured', function()
    for _, city in player:GetCities():Members() do
        local how = {[UnitOperationTypes.PARAM_FLAGS] = math.random(4) == 1 and CityDestroyDirectives.RAZE or CityDestroyDirectives.KEEP}
        -- Not for the own cities: the command may start for these too.
        for _ = 1, city:GetOriginalOwner() ~= me and NotificationManager.GetFirstEndTurnBlocking(me) == EndTurnBlockingTypes.ENDTURN_BLOCKING_CONSIDER_RAZE_CITY and 2 or 0 do
            if CityManager.CanStartCommand(city, CityCommandTypes.DESTROY, how) then CityManager.RequestCommand(city, CityCommandTypes.DESTROY, how) note('captured') break end
            how[UnitOperationTypes.PARAM_FLAGS] = CityDestroyDirectives.KEEP
        end
    end
end)

try('strike', function()
    for _, city in player:GetCities():Members() do
        local p = {[CityCommandTypes.PARAM_RANGED_ATTACK] = 1}
        local r = CityManager.GetCommandTargets(city, CityCommandTypes.RANGE_ATTACK, p)
        for i, kind in ipairs(r and r[CityCommandResults.PLOTS] and r[CityCommandResults.MODIFIERS] or {}) do
            if kind == CityCommandResults.MODIFIER_IS_TARGET then
                local plot = Map.GetPlotByIndex(r[CityCommandResults.PLOTS][i])
                local at = {[UnitOperationTypes.PARAM_X] = plot:GetX(), [UnitOperationTypes.PARAM_Y] = plot:GetY()}
                if CityManager.CanStartCommand(city, CityCommandTypes.RANGE_ATTACK, at) then CityManager.RequestCommand(city, CityCommandTypes.RANGE_ATTACK, at) note('strike') break end
            end
        end
    end
end)

try('buy', function()
    if math.random(3) > 1 then return end
    for _, yield in ipairs({'YIELD_GOLD', 'YIELD_FAITH'}) do
        local open = {}
        for _, city in player:GetCities():Members() do
            for row in GameInfo.Units() do
                local p = {[CityCommandTypes.PARAM_UNIT_TYPE] = row.Hash, [CityCommandTypes.PARAM_YIELD_TYPE] = GameInfo.Yields[yield].Index,
                           [CityCommandTypes.PARAM_MILITARY_FORMATION_TYPE] = MilitaryFormationTypes.STANDARD_MILITARY_FORMATION}
                if CityManager.CanStartCommand(city, CityCommandTypes.PURCHASE, p) then open[#open + 1] = {city, p} end
            end
        end
        local pick = any(open)
        if pick then CityManager.RequestCommand(pick[1], CityCommandTypes.PURCHASE, pick[2]) note(yield == 'YIELD_GOLD' and 'buy_gold' or 'buy_faith') end
    end
end)

-- In a war between people the army walks to the nearest of their cities.
local function goal(unit)
    local best, far
    for _, id in ipairs(people) do
        if player:GetDiplomacy():IsAtWarWith(id) then
            for _, c in Players[id]:GetCities():Members() do
                local d = Map.GetPlotDistance(unit:GetX(), unit:GetY(), c:GetX(), c:GetY())
                if not far or d < far then best, far = c, d end
            end
        end
    end
    return best
end

local function unit_order(unit)
    local info = GameInfo.Units[unit:GetType()]
    local function start(op, p)
        if UnitManager.CanStartOperation(unit, op, nil, p or {}) then
            UnitManager.RequestOperation(unit, op, p or {})
            return true
        end
    end
    local ok, r = UnitManager.CanStartCommand(unit, UnitCommandTypes.PROMOTE, true, true)
    local promotion = ok and r and any(r[UnitCommandResults.PROMOTIONS] or {})
    if promotion then UnitManager.RequestCommand(unit, UnitCommandTypes.PROMOTE, {[UnitCommandTypes.PARAM_PROMOTION_TYPE] = promotion}) return 'promote' end
    for _, name in ipairs({'FOUND_RELIGION', 'SPREAD_RELIGION', 'EVANGELIZE_BELIEF'}) do
        local op = UnitOperationTypes[name]
        if op and start(op, {[UnitOperationTypes.PARAM_X] = unit:GetX(), [UnitOperationTypes.PARAM_Y] = unit:GetY()}) then return name:lower() end
    end
    if UnitCommandTypes.ACTIVATE_GREAT_PERSON and UnitManager.CanStartCommand(unit, UnitCommandTypes.ACTIVATE_GREAT_PERSON, nil, true) then
        UnitManager.RequestCommand(unit, UnitCommandTypes.ACTIVATE_GREAT_PERSON) return 'great_used'
    end
    if (info.RangedCombat or 0) > 0 or (info.Bombard or 0) > 0 then
        local t = UnitManager.GetOperationTargets(unit, UnitOperationTypes.RANGE_ATTACK)
        for i, kind in ipairs(t and t[UnitOperationResults.PLOTS] and t[UnitOperationResults.MODIFIERS] or {}) do
            if kind == UnitOperationResults.MODIFIER_IS_TARGET then
                local plot = Map.GetPlotByIndex(t[UnitOperationResults.PLOTS][i])
                if start(UnitOperationTypes.RANGE_ATTACK, {[UnitOperationTypes.PARAM_X] = plot:GetX(), [UnitOperationTypes.PARAM_Y] = plot:GetY()}) then return 'shoot' end
            end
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
            if plot:IsCity() and plot:GetOwner() ~= me and player:GetDiplomacy():IsAtWarWith(plot:GetOwner())
               and start(UnitOperationTypes.MOVE_TO, {[UnitOperationTypes.PARAM_X] = plot:GetX(), [UnitOperationTypes.PARAM_Y] = plot:GetY(),
                         [UnitOperationTypes.PARAM_MODIFIERS] = UnitOperationMoveModifiers.ATTACK}) then return 'storm' end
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
        local city = (info.Combat or 0) > 0 and goal(unit)
        if city then
            local best = Map.GetPlotDistance(unit:GetX(), unit:GetY(), city:GetX(), city:GetY())
            for _, i in ipairs(reach) do
                local q = Map.GetPlotByIndex(i)
                local d = Map.GetPlotDistance(q:GetX(), q:GetY(), city:GetX(), city:GetY())
                if d < best then best, plot = d, q end
            end
        end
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

-- What the rules made of the orders so far, to see that they really arrive.
local facts = {}
try('facts', function()
    local culture, wars, routes, promotions, slots = player:GetCulture(), 0, 0, 0, 0
    for _, id in ipairs(people) do if player:GetDiplomacy():IsAtWarWith(id) then wars = wars + 1 end end
    for i = 0, culture:GetNumPolicySlots() - 1 do if culture:GetSlotPolicy(i) >= 0 then slots = slots + 1 end end
    for _, u in player:GetUnits():Members() do promotions = promotions + #(u:GetExperience():GetPromotions() or {}) end
    for _, c in player:GetCities():Members() do routes = routes + #(c:GetTrade():GetOutgoingRoutes() or {}) end
    local envoys = 0
    for _, id in ipairs(PlayerManager.GetAliveMinorIDs()) do envoys = envoys + Players[id]:GetInfluence():GetTokensReceived(me) end
    local _, governors = player:GetGovernors():GetGovernorList()
    facts = {'government=' .. culture:GetCurrentGovernment(), 'policies=' .. slots .. '/' .. culture:GetNumPolicySlots(), 'envoys=' .. envoys,
             'governors=' .. #(governors or {}), 'pantheon=' .. player:GetReligion():GetPantheon(), 'religion=' .. player:GetReligion():GetReligionTypeCreated(),
             'promotions=' .. promotions, 'routes=' .. routes, 'wars=' .. wars, 'gold=' .. math.floor(player:GetTreasury():GetGoldBalance())}
end)

local out = {}
for k, v in pairs(done) do out[#out + 1] = k .. '=' .. v end
table.sort(out)
print('@turn ' .. turn .. ' cities=' .. player:GetCities():GetCount() .. ' units=' .. player:GetUnits():GetCount()
      .. ' orders: ' .. table.concat(out, ' ') .. ' | ' .. table.concat(facts, ' '))
