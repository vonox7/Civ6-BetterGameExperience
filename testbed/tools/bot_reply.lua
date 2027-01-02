-- Run after bot_next.lua, step by step (STEP is replaced): the one who got an offer looks at it, accepts it, and all leave the screens.
local me, step = Game.GetLocalPlayer(), STEP
for _, id in ipairs(PlayerManager.GetAliveMajorIDs()) do
    if id ~= me and Players[id]:IsHuman() and Players[me]:GetDiplomacy():HasMet(id) then
        local s = DiplomacyManager.FindOpenSessionID(me, id)
        if step == 1 and not TB_offered then
            TB_pending = TB_pending or {}
            TB_pending[id] = DealManager.HasPendingDeal(me, id)
            if TB_pending[id] then DealManager.ViewPendingDeal(me, id) end
        elseif step == 2 and not TB_offered then
            local d = DealManager.GetWorkingDeal(DealDirection.INCOMING, me, id)
            local n = d and d:GetItemCount() or 0
            if n > 0 and (TB_pending[id] or s) then
                DealManager.CopyIncomingToOutgoingWorkingDeal(me, id)
                DealManager.SendWorkingDeal(DealProposalAction.ACCEPTED, me, id)
                print('@accepts ' .. n .. ' things from ' .. id .. ', valid ' .. tostring(d:IsValid()) .. ', session ' .. tostring(s))
            end
        elseif step == 3 and s then DiplomacyManager.CloseSession(s) end
    end
end
if step == 3 then TB_offered = nil end
