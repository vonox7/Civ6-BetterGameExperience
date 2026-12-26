-- ===========================================================================
-- BetterGameExperience : nombre de cités-États gardé quand la taille de carte ne change pas, ajouté
-- à la fin de GameSetupLogic.lua (du jeu ou de MPH) par le proxy de démarrage
-- (startup_proxy/src/presets_mph.rs).
--
-- MapSize_ValueChanged remet CITY_STATE_COUNT au défaut de la taille à chaque appel. Il est aussi
-- appelé quand seules les bornes de MapConfiguration sont à resynchroniser (ouverture du salon,
-- autre contexte) : le nombre choisi par l'hôte était alors perdu. La taille vue au dernier appel
-- est rangée dans la config de partie (BGD_CS_TAILLE, commune à tous les contextes) : même taille et
-- nombre dans les nouvelles bornes, il est remis. Taille changée (choix de l'hôte, preset) ou
-- inconnue : le défaut de la taille, comme le jeu.
-- ===========================================================================
(function()
local ok, err = pcall(function()
	if MapSize_ValueChanged == nil or GameConfiguration == nil or MapConfiguration == nil then return; end
	if MapSize_ValueChanged == BGD_MapSizeGardee then return; end
	local base = MapSize_ValueChanged;
	BGD_MapSizeGardee = function(p, ...)
		local taille = MapConfiguration.GetValue("MAP_SIZE");
		local vue = GameConfiguration.GetValue("BGD_CS_TAILLE");
		local avant = GameConfiguration.GetValue("CITY_STATE_COUNT");
		base(p, ...);
		if taille == nil then return; end
		GameConfiguration.SetValue("BGD_CS_TAILLE", taille);
		if vue ~= taille or type(avant) ~= "number" then return; end
		local min, max = MapConfiguration.GetMinMinorPlayers(), MapConfiguration.GetMaxMinorPlayers();
		if avant < min or avant > max or GameConfiguration.GetValue("CITY_STATE_COUNT") == avant then return; end
		GameConfiguration.SetValue("CITY_STATE_COUNT", avant);
		Network.BroadcastGameConfig(true);
		if Civ6Proxy_Journal ~= nil then
			Civ6Proxy_Journal("presets : taille de carte inchangée, " .. avant .. " cités-États gardées");
		end
	end;
	MapSize_ValueChanged = BGD_MapSizeGardee;
end);
if not ok then
	print("BGE taille echec " .. tostring(err));
end
end)();
