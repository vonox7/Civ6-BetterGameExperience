-- Votes in the World Congress as the OnAccept of WorldCongressPopup.lua does, with choices drawn from TB_vote (a number, equal runs vote equally).
-- TB_empty sends nothing. The turn is ended separately (SUBMIT in congress.py).
local me, wc = Game.GetLocalPlayer(), Game.GetWorldCongress()
if TB_empty or not Players[me]:IsAlive() then return end
math.randomseed((TB_vote or 1) * 100000 + Game.GetCurrentGameTurn() * 100 + me)
for _ = 1, 5 do math.random() end
local favor, cost = Players[me]:GetFavor(), wc:GetVotesandFavorCost(me)
local function votes()  -- As many as a random part of the favor pays for, at least the free one.
    local n, most = 1, math.random(4)
    while n < most and cost[n] and n < cost.MaxVotes and cost[n] <= favor do n = n + 1 end
    if (cost[n - 1] or 0) > favor then return 0 end
    favor = favor - (cost[n - 1] or 0)
    return n
end
if Game.GetCurrentTurnSegment() == DB.MakeHash('TURNSEG_WORLDCONGRESS_1') then
    for i, r in pairs(wc:GetResolutions(me)) do
        if type(i) == 'number' then
            local row, n = GameInfo.Resolutions[r.Type], 0
            for _ in ipairs(r.PossibleTargets) do n = n + 1 end
            local option, target, count = math.random(2), n > 0 and math.random(n) or 0, votes()
            if count > 0 and target > 0 then
                UI.RequestPlayerOperation(me, PlayerOperations.WORLD_CONGRESS_RESOLUTION_VOTE, {
                    [PlayerOperations.PARAM_RESOLUTION_TYPE] = row.Hash, [PlayerOperations.PARAM_WORLD_CONGRESS_VOTES] = count,
                    [PlayerOperations.PARAM_RESOLUTION_OPTION] = option, [PlayerOperations.PARAM_RESOLUTION_SELECTION] = target - 1})
            end
            print('@vote ' .. me .. ' ' .. row.ResolutionType .. ' option ' .. option .. ' target ' .. target .. '/' .. n .. ' = ' .. tostring(r.PossibleTargets[target]) .. ' votes ' .. count)
        end
    end
end
for kind, c in pairs(wc:GetProposals(me).Proposals or {}) do
    for _, p in pairs(c.ProposalsOfType or {}) do
        local block = p.VotingRestriction and GameInfo.VotingBlockers[p.VotingRestriction]
        if not p.Disabled and not (block and (block.NoUpvote or block.NoDownvote)) then
            local count = votes() * (math.random(2) * 2 - 3)
            UI.RequestPlayerOperation(me, PlayerOperations.WORLD_CONGRESS_DISCUSSION_VOTE, {
                [PlayerOperations.PARAM_PLAYER_ONE] = p.Sender, [PlayerOperations.PARAM_PLAYER_TWO] = p.Target,
                [PlayerOperations.PARAM_WORLD_CONGRESS_VOTES] = count})
            print('@vote ' .. me .. ' proposal ' .. tostring(kind) .. ' of ' .. tostring(p.Sender) .. ' on ' .. tostring(p.Target) .. ' votes ' .. count)
        end
    end
end
