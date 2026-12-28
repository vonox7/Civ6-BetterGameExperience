-- ===========================================================================
-- BetterGameDLLs (src/mods/notifications.lua), inséré par le proxy dans NotificationPanel.lua juste
-- après include("NotificationPanel_", true), là où le joker aurait chargé le mod : les variables
-- locales du fichier (m_notifications) restent visibles, et Initialize() suit.
-- D'après NotificationClear (336tarot) : un bouton du panneau efface d'un clic les notifications que
-- le joueur peut fermer lui-même (les accords et les choix à faire restent). Réécrit : la liste vient
-- du panneau (m_notifications), sans l'anneau de 100 identifiants du mod, qui pouvait en perdre.
-- Chaque fermeture est celle d'un clic droit sur la notification.
-- The button has an instance manager of its own and goes away whenever the panel is emptied: the
-- panel then destroys all its controls (OnNotificationRefreshRequested), and a button kept in
-- m_genericItemIM or in m_bouton would be used after that. The next notification makes a new one.
-- ===========================================================================
do
	local BGD_AIDE = BGD_Txt("LOC_BGD_NOTIF_AIDE");

	local BGD_Add_jeu = OnDefaultAddNotification;
	local BGD_Release_jeu = ReleaseNotificationEntry;
	local BGD_Clear_jeu = ClearNotifications;
	local m_boutonIM = InstanceManager:new("ItemInstance", "Top", Controls.ScrollStack);
	local m_bouton = nil;

	local function BGD_Afficher()
		if m_bouton ~= nil then
			m_bouton.Top:SetHide(#m_genericItemIM.m_AllocatedInstances == 0);
		end
	end

	local function BGD_ToutEffacer()
		local ePlayer = Game.GetLocalPlayer();
		if ePlayer == nil or ePlayer < 0 then return; end
		local ids = {};
		for _, entry in pairs(m_notifications[ePlayer] or {}) do
			for _, id in ipairs(entry.m_IDs or {}) do table.insert(ids, id); end
		end
		for _, id in ipairs(ids) do
			local pNotification = NotificationManager.Find(ePlayer, id);
			if pNotification ~= nil and pNotification:CanUserDismiss() then
				NotificationManager.Dismiss(pNotification:GetPlayerID(), pNotification:GetID());
			end
		end
		BGD_Afficher();
	end

	local function BGD_Creer()
		local ePlayer = Game.GetLocalPlayer();
		if ePlayer == nil or ePlayer < 0 then return; end
		m_bouton = m_boutonIM:GetInstance();
		if m_bouton == nil then return; end
		m_bouton.Icon:SetTexture("QueueTrash");
		m_bouton.Icon:SetToolTipString(BGD_AIDE);
		m_bouton.CountImage:SetHide(true);
		m_bouton.TitleCount:SetHide(true);
		m_bouton.LeftArrow:SetHide(true);
		m_bouton.RightArrow:SetHide(true);
		m_bouton.PagePipStack:SetHide(true);
		local function Clic() UI.PlaySound("Play_UI_Click"); BGD_ToutEffacer(); end
		m_bouton.MouseInArea:RegisterCallback(Mouse.eLClick, Clic);
		m_bouton.MouseInArea:RegisterCallback(Mouse.eRClick, Clic);
		m_bouton.MouseOutArea:RegisterCallback(Mouse.eLClick, Clic);
		m_bouton.MouseOutArea:RegisterCallback(Mouse.eRClick, Clic);
	end

	function OnDefaultAddNotification(pNotification)
		if m_bouton == nil then BGD_Creer(); end
		BGD_Add_jeu(pNotification);
		BGD_Afficher();
	end

	function ReleaseNotificationEntry(playerID, notificationID, isShuttingDown)
		BGD_Release_jeu(playerID, notificationID, isShuttingDown);
		BGD_Afficher();
	end

	function ClearNotifications()
		BGD_Clear_jeu();
		if m_bouton ~= nil then
			m_bouton = nil;
			m_boutonIM:DestroyInstances();
		end
	end
end
