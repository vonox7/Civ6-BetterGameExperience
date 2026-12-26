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
-- suivante. Un emplacement pris par un humain : rien (le swap demanderait son accord).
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
	local hoteDeplace = nil;

	-- Hôte au 2e emplacement pour les presets PPL, une fois par choix du preset dans le salon.
	local function PlacerHote(preset)
		if not HOTE_DEUXIEME[preset] then
			hoteDeplace = nil;
			return;
		end
		-- Hors salon : la demande sera faite dans le prochain salon.
		if not Network.IsInSession() then
			hoteDeplace = nil;
			return;
		end
		if hoteDeplace == preset or Network.RequestPlayerIDChange == nil then return; end
		local moi = Network.GetLocalPlayerID();
		if moi == 1 then
			hoteDeplace = preset;
			return;
		end
		if moi ~= 0 or Network.GetChangePlayerID(moi) == 1 then return; end
		local pc = PlayerConfigurations[1];
		if pc == nil or pc:GetCivilizationLevelTypeID() ~= CivilizationLevelTypes.CIVILIZATION_LEVEL_FULL_CIV then return; end
		local s = pc:GetSlotStatus();
		if (s ~= SlotStatus.SS_OPEN and s ~= SlotStatus.SS_COMPUTER) or (pc.IsLocked ~= nil and pc:IsLocked()) then return; end
		hoteDeplace = preset;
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
