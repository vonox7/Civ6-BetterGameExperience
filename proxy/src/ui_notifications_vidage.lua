-- ===========================================================================
-- Civ6RolloverProxy (src/ui_notifications_vidage.lua), added by the proxy at the end of
-- NotificationPanel.lua: notifications left behind when the panel is emptied (hang or crash).
-- ClearNotifications walks each m_IDs list with ipairs while ReleaseNotificationEntry removes from
-- that same list, so every second notification of a stack is skipped and its entry stays.
-- OnNotificationRefreshRequested then destroys all controls. The entry left over still holds the
-- destroyed ones, and the next notification of its type registers callbacks on them: the game
-- loops for ever or writes to freed memory.
-- ClearNotifications (the game's, or the one of a mod) runs first, unchanged. What it left is then
-- released from a copy of the lists. m_notifications is a local of the panel, visible here because
-- this block is compiled in the same text.
-- ===========================================================================
do
	local Vidage_Ok, Vidage_Err = pcall(function()
		if BGD_NotificationsVidees ~= nil or type(m_notifications) ~= "table"
			or type(ClearNotifications) ~= "function" or type(ReleaseNotificationEntry) ~= "function" then
			return;
		end
		BGD_NotificationsVidees = true;

		local ClearNotifications_jeu = ClearNotifications;

		function ClearNotifications(...)
			ClearNotifications_jeu(...);
			local ok, err = pcall(function()
				local left = {};
				for playerID, playerTable in pairs(m_notifications) do
					for _, entry in pairs(playerTable) do
						for _, id in ipairs(entry.m_IDs) do
							table.insert(left, { playerID, id });
						end
					end
				end
				for _, one in ipairs(left) do
					ReleaseNotificationEntry(one[1], one[2], true);
				end
			end);
			if not ok then
				print("BGE notifications : echec " .. tostring(err));
			end
		end
	end);
	if not Vidage_Ok then
		print("BGE notifications : echec " .. tostring(Vidage_Err));
	end
end
