-- ===========================================================================
-- Civ6RolloverProxy (src/ui_epingles_fenetre.lua): map pin popup fix (see map_pins/README.md). The
-- proxy appends it to MapPinPopup.lua, always, after `local EpinglesFenetre_DoubleClic`, and it
-- reads the file's locals (g_iconOptionEntries):
-- - Enter confirms, like OK, and stops there. The popup handled only Escape: Enter went on to the
--   action panel, which ends the turn, as soon as the name box no longer had the focus;
-- - the name box gives up the keyboard focus when the popup hides. It keeps it (KeepFocus), so
--   until the next click every key went to the hidden box: no hotkey worked;
-- - with `ui_epingles_touches` (EpinglesFenetre_DoubleClic), a double click on an icon selects it
--   and confirms, like OK.
-- DMT includes MapPinPopup.lua: the calls go through the globals OnOk and OnIconOption, so its
-- own versions run. Everything runs under pcall: a failure writes `EpinglesFenetre echec <error>`
-- to Lua.log and leaves the popup as it was.
-- ===========================================================================
do
local EpinglesFenetre_Ok, EpinglesFenetre_Err = pcall(function()
	if EpinglesFenetre_Pose then
		return;
	end
	if type(g_iconOptionEntries) ~= "table" or type(KeyHandler) ~= "function"
		or type(PopulateIconOptions) ~= "function" or Controls.PinName == nil then
		error("MapPinPopup.lua inattendu");
	end
	EpinglesFenetre_Pose = true;

	if EpinglesFenetre_DoubleClic then
		local function SetDoubleClick()
			for section, entries in ipairs(g_iconOptionEntries) do
				for index, entry in ipairs(entries) do
					entry.Instance.IconOptionButton:RegisterCallback(Mouse.eLDblClick, function()
						if not ContextPtr:IsHidden() then
							OnIconOption(index, section);
							OnOk();
						end
					end);
				end
			end
		end
		-- PopulateIconOptions rebuilds the icons when the local player changes.
		local BasePopulate = PopulateIconOptions;
		PopulateIconOptions = function(...)
			BasePopulate(...);
			SetDoubleClick();
		end
		SetDoubleClick();
	end

	local BaseKeyHandler = KeyHandler;
	KeyHandler = function(key)
		if key == Keys.VK_RETURN then
			OnOk();
			return true;
		end
		return BaseKeyHandler(key);
	end
	-- MapPinPopup.lua sets no hide handler (checked by the proxy).
	ContextPtr:SetHideHandler(function()
		Controls.PinName:DropFocus();
	end);
	print("EpinglesFenetre\tactif");
end);
if not EpinglesFenetre_Ok then
	print("EpinglesFenetre\techec\t" .. tostring(EpinglesFenetre_Err));
end
end
