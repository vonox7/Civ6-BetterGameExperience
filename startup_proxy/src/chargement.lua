-- ===========================================================================
-- BetterGameDLLs : correctifs POL des parties locales, ajouté à la fin de LoadScreen.lua par le
-- proxy de démarrage (startup_proxy/src/salon.rs). Fonctions natives posées par le proxy :
--   Civ6Proxy_FixerPol(actif, raison)  -> état lu par le proxy de GameCore (1 ou 0)
--   Civ6Proxy_FixerDeparts(actif, raison) -> the same for the drop protection (salon.lua)
--   Civ6Proxy_NiveauDeparts()          -> this proxy's drop protection level
--   Civ6Proxy_PolBits()                -> les bits des correctifs POL de ce portage (salon.lua) ;
--                                         absente sur un Mac qui n'en pose aucun
--   Civ6Proxy_FixerPolBits(bits, raison) -> bits lus par le proxy de GameCore avec l'état POL
--   Civ6Proxy_Journal(texte)           -> écrit dans RolloverProxy.log
--   Civ6Proxy_PartieReseau(actif)      -> 1 pour une partie en réseau en direct (ni solo, ni hotseat,
--                                         ni PlayByCloud), lu par le proxy de GameCore
--   Civ6Proxy_PrioritesTour(actif)     -> 1 si l'option de partie BGD_PRIORITES_TOUR est cochée
--                                         (option_partie.lua), lu par le proxy de GameCore
--   Civ6Proxy_DureeGuerre(valeur)      -> valeur de l'option de partie BGD_DUREE_GUERRE, un entier en
--                                         texte ("0" : ne rien changer), lue par le proxy de GameCore
-- Une partie qui n'est pas en réseau (solo, hotseat) ne tourne que sur cette machine : rien à
-- désynchroniser, les correctifs POL y sont actifs. En réseau, c'est le salon qui a décidé
-- (salon.lua).
-- In a network game, one case is corrected here: the host's last verdict reached this machine
-- after its lobby stopped following it (launch countdown), so the lobby concluded "off" while
-- everyone else had "on". The player configurations as loaded with the game hold that last
-- verdict: if it is active and names this machine, POL is turned on. Never turned off here. The
-- same for the host's drop protection verdict.
-- The POL bits (salon.lua) are set to the host's bits verdict of this game whenever POL is on at
-- launch, up or down: a player who connects after the countdown can still lower the host's verdict,
-- and every machine must load with the host's last one. They need POL on.
-- Checked when the game is loaded and again when the load screen closes: a verdict received during
-- the load (a player who joined a game in progress) is applied before the player plays.
-- ===========================================================================

-- The lobby's rule (salon.lua, BGD_PolActifs), on the launch data: the host's verdict is active, for
-- our version, carries the token of the host's own announcement, and lists our token.
local function BGD_PolAuLancement()
	local moi, hote = Network.GetLocalPlayerID(), Network.GetGameHostPlayerID();
	local cm, ch = PlayerConfigurations[moi], PlayerConfigurations[hote];
	if cm == nil or ch == nil then return false; end
	local version, _, perso = string.match(tostring((cm:GetValue("BGD_VERSION"))), "^([^@#:]*)@([^@#:]*)#([^@#:,]*)$");
	local _, jetonHote = string.match(tostring((ch:GetValue("BGD_VERSION"))), "^([^@#:]*)@([^@#:]*)#([^@#:,]*)$");
	local vVersion, vJeton, actif, liste = string.match(tostring((ch:GetValue("BGD_VERDICT"))), "^([^@#:]*)@([^@#:]*):([01]):(.*)$");
	if version == nil or jetonHote == nil or vVersion == nil then return false; end
	if actif ~= "1" or vVersion ~= version or vJeton ~= jetonHote then return false; end
	if moi == hote then return true; end
	for j in string.gmatch(liste, "[^,]+") do
		if j == perso then return true; end
	end
	return false;
end

-- The lobby's rule for the drop protection (salon.lua, BGD_DepartsActifs), on the launch data: the
-- host's drop verdict is active, of our level, carries the token of the host's own announcement, and
-- the host's verdict lists our token. Our version does not matter.
local function BGD_DepartsAuLancement()
	if Civ6Proxy_FixerDeparts == nil or Civ6Proxy_NiveauDeparts == nil then return false; end
	local moi, hote = Network.GetLocalPlayerID(), Network.GetGameHostPlayerID();
	local cm, ch = PlayerConfigurations[moi], PlayerConfigurations[hote];
	if cm == nil or ch == nil then return false; end
	local _, _, perso = string.match(tostring((cm:GetValue("BGD_VERSION"))), "^([^@#:]*)@([^@#:]*)#([^@#:,]*)$");
	local _, jetonHote = string.match(tostring((ch:GetValue("BGD_VERSION"))), "^([^@#:]*)@([^@#:]*)#([^@#:,]*)$");
	local niveau, dJeton, actif = string.match(tostring((ch:GetValue("BGD_VERDICT_DEPARTS"))), "^(%d+)@([^@#:]*):([01])$");
	if perso == nil or jetonHote == nil or niveau == nil then return false; end
	if actif ~= "1" or niveau ~= string.format("%d", Civ6Proxy_NiveauDeparts()) or dJeton ~= jetonHote then return false; end
	if moi == hote then return true; end
	local _, vJeton, _, liste = string.match(tostring((ch:GetValue("BGD_VERDICT"))), "^([^@#:]*)@([^@#:]*):([01]):(.*)$");
	if vJeton ~= jetonHote then return false; end
	for j in string.gmatch(liste, "[^,]+") do
		if j == perso then return true; end
	end
	return false;
end

-- La règle du salon pour les bits des correctifs POL (salon.lua, BGD_PolBitsActifs), sur les données
-- de lancement : avec les correctifs POL au lancement, les bits du verdict de l'hôte qui porte le
-- jeton de sa propre annonce (le proxy n'en garde que ceux de son portage). nil sinon : rien à
-- changer. Une machine sans ces correctifs (un Mac qui n'en pose aucun) n'a pas la native.
local function BGD_PolBitsAuLancement()
	if Civ6Proxy_FixerPolBits == nil or not BGD_PolAuLancement() then return nil; end
	local ch = PlayerConfigurations[Network.GetGameHostPlayerID()];
	local _, jetonHote = string.match(tostring((ch:GetValue("BGD_VERSION"))), "^([^@#:]*)@([^@#:]*)#([^@#:,]*)$");
	local bits, bJeton = string.match(tostring((ch:GetValue("BGD_VERDICT_POL_BITS"))), "^(%d+)@([^@#:]*)$");
	if bits == nil or jetonHote == nil or bJeton ~= jetonHote then return nil; end
	return tonumber(bits);
end

-- Option de partie « Fair Wonders & Great People (BGE) ». Elle change la simulation : toutes les machines
-- la lisent dans la configuration de la partie, la même pour toutes, avant le premier ordre du jeu
-- (les messages reçus pendant le chargement attendent sa fin). Posée à chaque chargement, à 0 aussi :
-- hors réseau en direct, option absente ou décochée. À part du reste, dont une erreur ne doit pas la
-- laisser à la valeur de la partie précédente.
local function BGD_PrioritesDuChargement()
	if Civ6Proxy_PrioritesTour == nil then return; end
	local ok, cochee = pcall(function()
		if not GameConfiguration.IsNetworkMultiplayer() or GameConfiguration.IsPlayByCloud()
			or GameConfiguration.IsHotseat() then return false; end
		-- Passer par une variable : GetValue d'une clé absente ne rend aucune valeur.
		local v = GameConfiguration.GetValue("BGD_PRIORITES_TOUR");
		return v == true or v == 1;
	end);
	Civ6Proxy_PrioritesTour((ok and cochee) and 1 or 0);
	if not ok and Civ6Proxy_Journal ~= nil then
		Civ6Proxy_Journal("chargement : option BGD_PRIORITES_TOUR illisible, décochée : " .. tostring(cochee));
	end
end

-- Option de partie « Minimum War Duration (BGE) » : un entier, à part du reste et posé à chaque
-- chargement comme la précédente. 0 hors réseau en direct, option absente ou laissée par défaut ; le
-- proxy refuse toute valeur hors du menu (proxy/src/duree_guerre_regle.rs). Passée en texte entier :
-- HavokScript peut écrire 10 « 10.0 ».
local function BGD_GuerreDuChargement()
	if Civ6Proxy_DureeGuerre == nil then return; end
	local ok, texte = pcall(function()
		if not GameConfiguration.IsNetworkMultiplayer() or GameConfiguration.IsPlayByCloud()
			or GameConfiguration.IsHotseat() then return "0"; end
		local v = GameConfiguration.GetValue("BGD_DUREE_GUERRE");
		local n = tonumber(v);
		if n == nil or n % 1 ~= 0 then return "0"; end
		return string.format("%d", n);
	end);
	Civ6Proxy_DureeGuerre(ok and texte or "0");
	if not ok and Civ6Proxy_Journal ~= nil then
		Civ6Proxy_Journal("chargement : option BGD_DUREE_GUERRE illisible, valeur par défaut : " .. tostring(texte));
	end
end
-- Le proxy remet cette valeur à 0 quand il compile ce fichier, une fois par partie, avant les
-- événements plus bas. Si le jeu recharge à chaud ses fichiers d'interface pendant une partie (jamais vu
-- dans les journaux relevés), ces événements ne reviennent pas : la valeur est reposée tout de suite.
do
	local ok, aChaud = pcall(function() return ContextPtr:IsHotLoad(); end);
	if ok and aChaud then BGD_GuerreDuChargement(); end
end

if Civ6Proxy_FixerPol ~= nil then
	local dit, ditDeparts, ditBits = false, false, nil;
	local function BGD_PolDuChargement()
		local ok, err = pcall(function()
			if Civ6Proxy_PartieReseau ~= nil then
				local reseau = GameConfiguration.IsNetworkMultiplayer() and not GameConfiguration.IsPlayByCloud()
					and not GameConfiguration.IsHotseat();
				Civ6Proxy_PartieReseau(reseau and 1 or 0);
			end
			if not GameConfiguration.IsNetworkMultiplayer() then
				local raison = GameConfiguration.IsHotseat() and "hotseat" or "partie solo";
				Civ6Proxy_FixerPol(1, raison);
				if Civ6Proxy_FixerPolBits ~= nil and Civ6Proxy_PolBits ~= nil then
					Civ6Proxy_FixerPolBits(Civ6Proxy_PolBits(), raison);
				end
			elseif not GameConfiguration.IsPlayByCloud() then
				if BGD_PolAuLancement() then
					Civ6Proxy_FixerPol(1, "launch data");
					if Civ6Proxy_Journal ~= nil and not dit then
						dit = true;
						Civ6Proxy_Journal("load: POL fixes on (launch data)");
					end
				end
				if BGD_DepartsAuLancement() then
					Civ6Proxy_FixerDeparts(1, "launch data");
					if Civ6Proxy_Journal ~= nil and not ditDeparts then
						ditDeparts = true;
						Civ6Proxy_Journal("load: drop protection on (launch data)");
					end
				end
				local bits = BGD_PolBitsAuLancement();
				if bits ~= nil then
					Civ6Proxy_FixerPolBits(bits, "launch data");
					if Civ6Proxy_Journal ~= nil and ditBits ~= bits then
						ditBits = bits;
						Civ6Proxy_Journal("load: POL bits " .. string.format("%d", bits) .. " (launch data)");
					end
				end
			end
		end);
		if not ok and Civ6Proxy_Journal ~= nil then
			Civ6Proxy_Journal("chargement : erreur : " .. tostring(err));
		end
	end
	Events.LoadScreenContentReady.Add(function()
		dit, ditDeparts, ditBits = false, false, nil;
		BGD_PrioritesDuChargement();
		BGD_GuerreDuChargement();
		BGD_PolDuChargement();
	end);
	Events.LoadScreenClose.Add(function()
		BGD_PrioritesDuChargement();
		BGD_GuerreDuChargement();
		BGD_PolDuChargement();
	end);
end
