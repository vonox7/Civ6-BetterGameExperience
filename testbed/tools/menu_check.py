"""Does the game's own load menu accept a save? Opens the menu of game d, selects each save and reads the Load button.

    python3 testbed/tools/menu_check.py multi_t107 multi_t76

Saves of the testbed folder; nothing is loaded."""
import shutil
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent.parent))
import civ

D = civ.Player("d")

CHECK = """
    local found = false
    for i, f in ipairs(g_FileList or {}) do
        if f.Name and string.find(f.Name, 'check_%s', 1, true) then
            found = true
            SetSelected(i)
            local errors = Modding.CheckRequirements(f.RequiredMods or {}, g_GameType)
            local list = {}
            for k, v in pairs(errors or {}) do list[#list + 1] = tostring(k) .. '=' .. tostring(v) end
            print('mods', #(f.RequiredMods or {}), 'button disabled', Controls.ActionButton:IsDisabled(), 'errors', #list, table.concat(list, ' '))
        end
    end
    if not found then print('not in the list of ' .. #(g_FileList or {})) end"""


def main(saves):
    civ.quiet([D])
    copies = [D.saves("Single") / f"check_{s}.Civ6Save" for s in saves]
    D.stop()
    civ.build_shim(), civ.steam(), civ.keep_preference()
    try:
        D.start(civ.BASELINE)
        civ.menu(D, civ.BASELINE)
        for s, copy in zip(saves, copies):
            shutil.copy(civ.BED / "saves" / f"{s}.Civ6Save", copy)
        D.lua("MainMenu", "UIManager:QueuePopup(ContextPtr:LookUpControl('/FrontEnd/MainMenu/LoadGameMenu'), PopupPriority.Current)")
        time.sleep(6)
        for s in saves:
            print(f"{s}:", *D.lua("LoadGameMenu", CHECK % s), flush=True)
            time.sleep(1)
            D.shot()
            shutil.copy(D.home / "shot.png", civ.BED / f"d/menu_{s}.png")
    finally:
        D.stop()
        for copy in copies:
            copy.unlink(missing_ok=True)


main(sys.argv[1:])
