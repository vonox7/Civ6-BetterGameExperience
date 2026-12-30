-- ===========================================================================
-- Civ6RolloverProxy (src/ui_congres_attente.lua), ajouté par le proxy à la fin de
-- WorldCongressBetweenTurns.lua, l'écran d'attente qui suit le vote. Le bouton BGD_Revoter (ajouté
-- à WorldCongressBetweenTurns.xml par le proxy) annule la fin de tour du joueur pour revenir au vote.
-- Il n'est montré que si le jeu l'acceptera :
-- - le proxy de GameCore le permet (Civ6RolloverProxy_Revote, posée par le proxy : détour posé et
--   correctifs POL actifs, src/congres.rs), pendant un segment de vote ;
-- - Player:CanUnreadyTurn() : tour fini, au moins un autre joueur encore en train de voter ;
-- - il reste du temps au minuteur du joueur (l'exe refuserait sinon).
-- La fenêtre de vote se rouvre d'elle-même (ui_congres_vote.lua). Un autre joueur qui revient au
-- vote repasse « en attente » dans la liste.
-- Joueurs absents (BGE-843EF6) : un joueur parti garde sa place humaine et l'hôte ne finit son tour
-- qu'après celui des autres. Le jeu l'affichait donc « en attente » jusqu'au bout, comme s'il bloquait
-- le vote. Un joueur non connecté ou éliminé est montré « Absent » et n'est plus attendu. Affichage seul.
-- Ce bloc partage les locales du fichier (m_kPlayerStages, m_uiPlayersByID…), auquel il est ajouté.
-- ===========================================================================
do
	local BGD_WC1 = DB.MakeHash("TURNSEG_WORLDCONGRESS_1");
	local BGD_WC2 = DB.MakeHash("TURNSEG_WORLDCONGRESS_2");

	local function BGD_Permis()
		if Civ6RolloverProxy_Revote == nil or Civ6RolloverProxy_Revote() ~= 1 then
			return false;
		end
		local segment = Game.GetCurrentTurnSegment();
		if segment ~= BGD_WC1 and segment ~= BGD_WC2 then
			return false;
		end
		local id = Game.GetLocalPlayer();
		local pPlayer = id ~= nil and id >= 0 and Players[id];
		local pConfig = pPlayer and PlayerConfigurations[id];
		if not pPlayer or (pConfig and pConfig:GetLeaderTypeName() == "LEADER_SPECTATOR") then
			return false;
		end
		return not pPlayer:IsTurnActive() and pPlayer:CanUnreadyTurn() and not UI.IsTurnTimerElapsed(id);
	end

	local function BGD_Maj()
		local bouton = Controls.BGD_Revoter;
		if bouton == nil then
			return;
		end
		bouton:SetHide(not (ContextPtr:IsVisible() and BGD_Permis()));
	end

	local function BGD_Revoter()
		if BGD_Permis() then
			UI.PlaySound("Play_UI_Click");
			UI.RequestAction(ActionTypes.ACTION_UNREADYTURN);
		end
		BGD_Maj();
	end

	-- Un joueur (local ou non) revenu au vote : de nouveau « en attente ».
	local function BGD_EnAttente(playerID)
		if playerID == nil or playerID < 0 then
			return;
		end
		m_kPlayerStages[playerID] = -1;
		local instance = m_uiPlayersByID[playerID];
		if instance then
			instance.BG:SetColor(COLOR_WAITING);
			instance.Label:SetText(LOC_PROPOSAL_WAITING);
		end
		UpdateCanContinue();
		BGD_Maj();
	end

	-- Étape d'un absent dans m_kPlayerStages : au-dessus de toute étape du congrès (donc plus attendu),
	-- et différente du math.huge du jeu, pour reconnaître au retour ceux qu'on a marqués ici.
	local BGD_ABSENT = 1000;
	local m_BGD_Partis = {};	-- départs reçus : à cet instant, le joueur peut encore être vu connecté

	-- `revenu` : joueur dont on vient de recevoir le retour.
	local function BGD_EstAbsent(id, revenu)
		if not Players[id]:IsAlive() then
			return true;
		end
		return id ~= revenu and (m_BGD_Partis[id] == true or not Network.IsPlayerConnected(id));
	end

	local function BGD_Absents(revenu)
		if not GameConfiguration.IsNetworkMultiplayer() or GameConfiguration.IsPlayByCloud() then
			return;
		end
		local vivants = {};	-- instance -> true : la réouverture de l'écran redistribue les instances
		for id, instance in pairs(m_uiPlayersByID) do
			if Players[id]:IsAlive() then vivants[instance] = true; end
		end
		for id, instance in pairs(m_uiPlayersByID) do
			local etape = m_kPlayerStages[id];
			-- Une IA est « prête » (math.huge) dès l'ouverture : laissée au jeu.
			if id ~= Game.GetLocalPlayer() and not (Players[id]:IsAI() and etape == math.huge) then
				if BGD_EstAbsent(id, revenu) then
					m_kPlayerStages[id] = BGD_ABSENT;
					if Players[id]:IsAlive() or not vivants[instance] then
						instance.BG:SetColor(COLOR_READY);
						instance.Label:SetText(BGD_Txt("LOC_BGD_CONGRES_ABSENT"));
					end
				elseif etape == BGD_ABSENT then
					-- Revenu : attendu si son tour est encore actif, sinon l'hôte l'a déjà fini.
					local actif = Players[id]:IsTurnActive();
					m_kPlayerStages[id] = actif and -1 or math.huge;
					instance.BG:SetColor(actif and COLOR_WAITING or COLOR_READY);
					instance.Label:SetText(actif and LOC_PROPOSAL_WAITING or LOC_PROPOSAL_SUBMITTED);
				end
			end
		end
	end

	-- Le jeu l'appelle à la fin de OnShow et de OnRemotePlayerTurnEnd (qui remet « envoyé »). Elle
	-- n'écrit que le texte d'état de l'écran : ne plus compter un absent ne ferme ni ne valide rien.
	local BGD_UpdateCanContinue = UpdateCanContinue;
	function UpdateCanContinue(revenu)
		local ok, err = pcall(BGD_Absents, revenu);
		if not ok then print("BGE congrès : absents : " .. tostring(err)); end
		BGD_UpdateCanContinue();
	end

	local function BGD_Depart(id)
		if id ~= nil then m_BGD_Partis[id] = true; end
		UpdateCanContinue();
	end

	local function BGD_Retour(id)
		if id ~= nil then m_BGD_Partis[id] = nil; end
		UpdateCanContinue(id);
	end

	local function BGD_Ajouter(nom, f)
		pcall(function() Events[nom].Add(f); end);
	end

	if GameCapabilities.HasCapability("CAPABILITY_WORLD_CONGRESS") and Controls.BGD_Revoter ~= nil then
		Controls.BGD_Revoter:SetText(BGD_Txt("LOC_BGD_CONGRES_REVOTER"));
		Controls.BGD_Revoter:SetToolTipString(BGD_Txt("LOC_BGD_CONGRES_REVOTER_AIDE"));
		Controls.BGD_Revoter:RegisterCallback(Mouse.eLClick, BGD_Revoter);
		Controls.BGD_Revoter:SetHide(true);
		LuaEvents.WorldCongressPopup_ShowWorldCongressBetweenTurns.Add(function() BGD_Maj(); end);
		BGD_Ajouter("TurnTimerUpdated", function() BGD_Maj(); end);
		BGD_Ajouter("RemotePlayerTurnEnd", function() BGD_Maj(); end);
		BGD_Ajouter("LocalPlayerTurnEnd", function() BGD_Maj(); end);
		BGD_Ajouter("RemotePlayerTurnUnready", BGD_EnAttente);
		BGD_Ajouter("LocalPlayerTurnUnready", function()
			if Game.GetLocalPlayer() >= 0 then m_kPlayerStages[Game.GetLocalPlayer()] = math.huge; end
			OnHide();
		end);
	end
	if GameCapabilities.HasCapability("CAPABILITY_WORLD_CONGRESS") then
		BGD_Ajouter("MultiplayerPrePlayerDisconnected", BGD_Depart);
		BGD_Ajouter("MultiplayerPostPlayerDisconnected", BGD_Depart);
		BGD_Ajouter("MultiplayerPlayerConnected", BGD_Retour);
	end
end
