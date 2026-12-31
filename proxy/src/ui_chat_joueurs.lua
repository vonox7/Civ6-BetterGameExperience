-- ===========================================================================
-- Civ6RolloverProxy (src/ui_chat_joueurs.lua), added by the proxy at the end of ChatPanel.lua (which
-- MPH's replacement includes). Bug fix, no setting.
-- The game rebuilds the chat's player list on every PlayerInfoChanged and GameConfigChanged: each map
-- pin placed, each pause, each vote of MPH. For each other player it reads the local player's Steam
-- friends one by one, to know whether to offer "Add friend". The more friends and players,
-- the longer the game froze, for a list that is usually closed.
-- - closed, the list is only marked as out of date, and rebuilt when it opens ;
-- - the friends are read once per game. A friend added during the game keeps the "Add friend" entry.
-- ===========================================================================
do
local BGD_ChatJoueursOk, BGD_ChatJoueursErr = pcall(function()
	if BGD_ChatJoueurs ~= nil then
		return;
	end
	local S = { stale = false, friends = nil };
	BGD_ChatJoueurs = S;

	local baseFriend = IsFriendRequestValidPull;
	IsFriendRequestValidPull = function(playerID)
		if not CanMakeFriends() or playerID == Game.GetLocalPlayer() then
			return false;
		end
		local networkID = PlayerConfigurations[playerID]:GetNetworkIdentifer();
		if networkID == nil then
			return false;
		end
		if S.friends == nil then
			local list = Network.GetFriends(Network.GetTransportType());
			local ids = {};
			for i = 0, list:GetFriendCount() - 1 do
				ids[#ids + 1] = list:GetFriendByIndex(i).ID;
			end
			S.friends = ids;
		end
		for _, id in ipairs(S.friends) do
			if id == networkID then
				return false;
			end
		end
		return true;
	end

	-- The entries of the menu are in a local table of ChatPanel.lua, which only this call shows.
	local basePull = PopulatePlayerPull;
	PopulatePlayerPull = function(playerID, pullDown, entries, ...)
		if type(entries) == "table" then
			for _, entry in ipairs(entries) do
				if entry.isValidFunction == baseFriend then
					entry.isValidFunction = IsFriendRequestValidPull;
				end
			end
		end
		return basePull(playerID, pullDown, entries, ...);
	end

	local function WhenOpen(base)
		return function(...)
			if Controls.PlayerListPanel:IsHidden() then
				S.stale = true;
				return;
			end
			return base(...);
		end
	end
	UpdatePlayerEntry = WhenOpen(UpdatePlayerEntry);
	BuildPlayerList = WhenOpen(BuildPlayerList);

	local baseToggle = TogglePlayerListPanel;
	TogglePlayerListPanel = function(...)
		baseToggle(...);
		if S.stale and not Controls.PlayerListPanel:IsHidden() then
			S.stale = false;
			BuildPlayerList();
		end
	end
	for _, name in ipairs({ "ShowPlayerListCheck", "ShowPlayerListButton", "PBCShowPlayerListCheck", "PBCShowPlayerListButton" }) do
		Controls[name]:RegisterCallback(Mouse.eLClick, TogglePlayerListPanel);
	end
end);
if not BGD_ChatJoueursOk then
	print("Civ6RolloverProxy ChatPanel: " .. tostring(BGD_ChatJoueursErr));
end
end
