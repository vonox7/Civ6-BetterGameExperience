-- ===========================================================================
-- BetterGameExperience : équipes des presets d'équipe de Multiplayer Helper, ajouté à la fin du
-- HostGame.lua de MPH par le proxy de démarrage (startup_proxy/src/presets_mph.rs). Fonctions
-- natives :
--   Civ6Proxy_EquipesPresets() -> 1 si le réglage equipes_presets est actif, sinon 0
--   Civ6Proxy_Journal(texte) -> écrit dans RolloverProxy.log
--
-- Quand l'hôte choisit CWC (MPH_PRESET 1), Squadrons CivFR (3), CPL Premier League (4), PPL Duel (8)
-- ou PPL Team (9), ou quand le nombre d'emplacements change sous l'un d'eux, les équipes sont posées
-- dans l'ordre des emplacements : 1v1 1-2 (Est contre Ouest de PPL Duel), 2v2 1-2-2-1, 3v3 1-2-2-1-1-2, 4v4 1-2-2-1-2-1-1-2. Hors de ces
-- changements, rien n'est réécrit : une équipe modifiée à la main reste. L'hôte seul écrit et
-- diffuse ; le contexte HostGame vit tout le salon et reçoit ses événements.
--
-- PPL Duel (8) et PPL Team (9) : dans le salon, l'hôte passe au 2e emplacement (identifiant 1). Il
-- en fait la demande comme le bouton de swap (Network.RequestPlayerIDChange), une fois par choix du
-- preset, si l'emplacement est ouvert ou tenu par une IA ; le jeu l'exécute à sa mise à jour
-- suivante. Un emplacement pris par un humain : abandon pour ce choix du preset (le swap demanderait
-- son accord, et partirait bien plus tard, à son départ).
-- L'hôte diffuse le swap avant de se l'appliquer : un joueur dont la connexion est traitée entre les
-- deux ne le reçoit jamais et se trompe d'emplacements (analyses/lobby/README.md). D'où :
-- - pas de demande pendant une arrivée (joueur réseau présent, emplacement pas encore TAKEN) ;
-- - une demande que l'emplacement ne permet plus est annulée, sinon elle resterait en attente ;
-- - le swap fait, les joueurs arrivés depuis la demande sont signalés au salon (salon.lua) par
--   LuaEvents.BGD_SwapArrivee(id).
-- ===========================================================================
(function()
local ok, err = pcall(function()
	if Events == nil or GameConfiguration == nil or PlayerConfigurations == nil or Events.GameConfigChanged == nil then
		return;
	end

	local function J(texte)
		if Civ6Proxy_Journal ~= nil then
			Civ6Proxy_Journal("presets : " .. texte);
		end
	end

	-- Équipes affichées 1 et 2 = identifiants 0 et 1.
	local MOTIFS = {
		[2] = { 1, 2 },
		[4] = { 1, 2, 2, 1 },
		[6] = { 1, 2, 2, 1, 1, 2 },
		[8] = { 1, 2, 2, 1, 2, 1, 1, 2 },
	};
	local PRESETS = { [1] = true, [3] = true, [4] = true, [8] = true, [9] = true };

	-- Emplacements de civilisation majeure qui jouent ou attendent un joueur, dans l'ordre. Les
	-- spectateurs de Better Spectator Mod (LEADER_SPECTATOR) n'ont pas d'équipe à jouer : ils
	-- sont sautés.
	local function Emplacements()
		local ids = {};
		for _, id in ipairs(GameConfiguration.GetParticipatingPlayerIDs()) do
			local pc = PlayerConfigurations[id];
			if pc ~= nil and pc:GetCivilizationLevelTypeID() == CivilizationLevelTypes.CIVILIZATION_LEVEL_FULL_CIV
				and pc:GetLeaderTypeName() ~= "LEADER_SPECTATOR" then
				local s = pc:GetSlotStatus();
				if s == SlotStatus.SS_TAKEN or s == SlotStatus.SS_COMPUTER or s == SlotStatus.SS_OPEN then
					table.insert(ids, id);
				end
			end
		end
		table.sort(ids);
		return ids;
	end

	local HOTE_DEUXIEME = { [8] = true, [9] = true };
	local DERNIER_EMPLACEMENT = 21;
	-- Hôte au 2e emplacement, un état par choix du preset : { preset, phase, connus }. `phase` : nil
	-- (rien demandé), "demande", "annule" (plus de demande, mais le swap peut encore arriver) ou
	-- "fini". `connus` : les autres joueurs connectés au moment de la demande et, une fois celle-ci
	-- annulée, ceux dont l'arrivée s'est terminée depuis, l'hôte toujours au premier emplacement.
	local hote = nil;

	local function Autres()
		local ids = {};
		for id = 0, DERNIER_EMPLACEMENT do
			if id ~= Network.GetLocalPlayerID() and Network.IsPlayerConnected(id) then
				table.insert(ids, id);
			end
		end
		return ids;
	end

	-- Un joueur connecté dont l'emplacement n'est pas encore pris : son arrivée est en cours.
	-- PlayerInfoChanged vient à la fin.
	local function EnArrivee(id)
		local pc = PlayerConfigurations[id];
		local s = pc ~= nil and pc:GetSlotStatus() or nil;
		return s ~= SlotStatus.SS_TAKEN and s ~= SlotStatus.SS_OBSERVER;
	end

	local function ArriveeEnCours()
		for _, id in ipairs(Autres()) do
			if EnArrivee(id) then return true; end
		end
		return false;
	end

	-- L'emplacement 1 : "humain", "libre" (ouvert ou IA), ou nil (fermé, verrouillé, absent).
	local function DeuxiemeEmplacement()
		local pc = PlayerConfigurations[1];
		if pc == nil then return nil; end
		local s = pc:GetSlotStatus();
		local libre = s == SlotStatus.SS_OPEN or s == SlotStatus.SS_COMPUTER;
		if Network.IsPlayerConnected(1) or not (libre or s == SlotStatus.SS_CLOSED) then return "humain"; end
		if not libre or pc:GetCivilizationLevelTypeID() ~= CivilizationLevelTypes.CIVILIZATION_LEVEL_FULL_CIV
			or (pc.IsLocked ~= nil and pc:IsLocked()) then
			return nil;
		end
		return "libre";
	end

	-- Le swap est fait : les joueurs arrivés depuis la demande l'ont peut-être manqué. L'emplacement 0,
	-- que nous quittons, compte aussi : un joueur arrivé au 1 entre-temps y a été échangé.
	local function SwapFait()
		hote.phase = "fini";
		for _, id in ipairs(Autres()) do
			if not hote.connus[id == 0 and 1 or id] then
				J("joueur " .. tostring(id) .. " connecté pendant le swap de l'hôte : il a pu le manquer");
				if LuaEvents ~= nil then
					LuaEvents.BGD_SwapArrivee(id);
				end
			end
		end
	end

	-- Retire notre demande, sauf si l'hôte en a fait une autre à la main depuis.
	local function Annuler(raison)
		hote.phase = "annule";
		local voulu = Network.GetChangePlayerID(Network.GetLocalPlayerID());
		if voulu ~= nil and voulu ~= -1 and voulu ~= 1 then
			J("2e emplacement abandonné (" .. raison .. "), demande de l'hôte vers " .. tostring(voulu) .. " gardée");
			return;
		end
		Network.RequestPlayerIDChange(NetPlayerTypes ~= nil and NetPlayerTypes.INVALID_PLAYERID or -1);
		J("demande du 2e emplacement annulée (" .. raison .. ")");
	end

	-- Hôte au 2e emplacement pour les presets PPL, une fois par choix du preset dans le salon.
	local function PlacerHote(preset)
		-- Hors salon : la demande sera faite dans le prochain salon.
		if not Network.IsInSession() then
			hote = nil;
			return;
		end
		if Network.RequestPlayerIDChange == nil then return; end
		local moi = Network.GetLocalPlayerID();
		if hote ~= nil and moi == 1 and (hote.phase == "demande" or hote.phase == "annule") then
			SwapFait();
		elseif hote ~= nil and moi ~= nil and moi > 1 then
			hote.phase = "fini";  -- parti ailleurs à la main
		elseif hote ~= nil and hote.phase == "annule" then
			-- Un swap fait bien plus tard, à la main, ne doit pas signaler tous les arrivés d'ici là.
			for _, id in ipairs(Autres()) do
				if not EnArrivee(id) then hote.connus[id] = true; end
			end
		end
		if not HOTE_DEUXIEME[preset] then
			if hote ~= nil and hote.phase == "demande" then
				Annuler("preset changé");
			end
			hote = nil;
			return;
		end
		if hote == nil or hote.preset ~= preset then
			if hote ~= nil and hote.phase == "demande" then
				hote.preset = preset;  -- de 8 à 9 ou l'inverse : la demande en cours vaut pour les deux
			else
				hote = { preset = preset };
			end
		end
		if hote.phase == "fini" or hote.phase == "annule" then return; end
		if hote.phase == "demande" then
			if moi == 0 and DeuxiemeEmplacement() ~= "libre" then
				Annuler("emplacement pris, fermé ou verrouillé");
			end
			return;
		end

		if moi ~= 0 then
			if moi ~= nil and moi > 0 then hote.phase = "fini"; end
			return;
		end
		local etat = DeuxiemeEmplacement();
		if etat == "humain" then
			hote.phase = "fini";
			J("preset " .. tostring(preset) .. ", 2e emplacement pris par un joueur : l'hôte reste au premier");
			return;
		end
		if etat == nil or ArriveeEnCours() or Network.GetChangePlayerID(moi) == 1 then return; end
		hote.connus = {};
		for _, id in ipairs(Autres()) do hote.connus[id] = true; end
		hote.phase = "demande";
		Network.RequestPlayerIDChange(1);
		J("preset " .. tostring(preset) .. ", hôte demandé au 2e emplacement");
	end

	-- Dernière composition traitée : preset et emplacements. Posée avant d'écrire, pour que les
	-- PlayerInfoChanged de nos propres SetTeam ne relancent rien.
	local signature = nil;

	local function Appliquer()
		if Civ6Proxy_EquipesPresets == nil or Civ6Proxy_EquipesPresets() ~= 1 then
			signature = nil;
			return;
		end
		if Network.IsInSession() and not Network.IsGameHost() then return; end
		if GameConfiguration.IsNetworkMultiplayer ~= nil and not GameConfiguration.IsNetworkMultiplayer() then return; end
		if GameConfiguration.IsSavedGame ~= nil and GameConfiguration.IsSavedGame() then return; end
		if GameConfiguration.GetGameState() ~= GameStateTypes.GAMESTATE_PREGAME then return; end

		local preset = GameConfiguration.GetValue("MPH_PRESET");
		PlacerHote(preset);
		local ids = Emplacements();
		local motif = PRESETS[preset] and MOTIFS[#ids] or nil;
		local sig = motif and (tostring(preset) .. ":" .. table.concat(ids, ",")) or nil;
		if sig == signature then return; end
		signature = sig;
		if motif == nil then return; end

		local poses = {};
		for i, id in ipairs(ids) do
			local equipe = motif[i] - 1;
			local pc = PlayerConfigurations[id];
			if pc:GetTeam() ~= equipe then
				pc:SetTeam(equipe);
				if Network.IsInSession() then
					Network.BroadcastPlayerInfo(id);
				end
			end
			table.insert(poses, id .. "=" .. motif[i]);
		end
		J("preset " .. tostring(preset) .. ", équipes " .. table.concat(poses, " "));
	end

	local function Sur()
		local ok2, err2 = pcall(Appliquer);
		if not ok2 then
			J("erreur : " .. tostring(err2));
		end
	end
	Events.GameConfigChanged.Add(Sur);
	if Events.PlayerInfoChanged ~= nil then
		Events.PlayerInfoChanged.Add(Sur);
	end
end);
if not ok then
	print("BGE presets echec " .. tostring(err));
	if Civ6Proxy_Journal ~= nil then
		Civ6Proxy_Journal("presets : erreur au chargement : " .. tostring(err));
	end
end
end)();
