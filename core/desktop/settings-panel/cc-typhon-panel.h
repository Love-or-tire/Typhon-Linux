/* SPDX-License-Identifier: GPL-2.0-or-later */
#pragma once

#include <shell/cc-panel.h>

G_BEGIN_DECLS

#define CC_TYPE_TYPHON_PANEL (cc_typhon_panel_get_type ())
G_DECLARE_FINAL_TYPE (CcTyphonPanel, cc_typhon_panel, CC, TYPHON_PANEL, CcPanel)

G_END_DECLS
