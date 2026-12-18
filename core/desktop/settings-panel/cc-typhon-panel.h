/* SPDX-License-Identifier: GPL-2.0-or-later */
#pragma once

#include <shell/cc-panel.h>

G_BEGIN_DECLS

#define CC_TYPE_TYPHON_PANEL (cc_typhon_panel_get_type ())
G_DECLARE_FINAL_TYPE (CcTyphonPanel, cc_typhon_panel, CC, TYPHON_PANEL, CcPanel)

#define CC_TYPE_DYNAMIC_ISLAND_PANEL (cc_dynamic_island_panel_get_type ())
G_DECLARE_FINAL_TYPE (CcDynamicIslandPanel, cc_dynamic_island_panel, CC, DYNAMIC_ISLAND_PANEL, CcPanel)

#define CC_TYPE_TWEAKS_PANEL (cc_tweaks_panel_get_type ())
G_DECLARE_FINAL_TYPE (CcTweaksPanel, cc_tweaks_panel, CC, TWEAKS_PANEL, CcPanel)

G_END_DECLS
