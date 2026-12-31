#!/usr/bin/env bash
# Fail on what the HIG rules forbid and a program can see
# (openspec/changes/port-desktop-to-relm4/hig.md). The rest is looked at in
# screenshots.
#
#   desktop/hig-check.sh [FOLDER...]    default: the crates that draw
#
# A line that is right anyway says why: `// hig: <reason>` (`/* hig: ... */`
# in CSS), at its end or on the line before.
set -euo pipefail
cd "$(dirname "$0")"

if [ $# -gt 0 ]; then
  roots=("$@")
else
  roots=(base markdown shell tree editor preview viewers knowledge vaults agent app)
fi
mapfile -t rust < <(find "${roots[@]}" -name '*.rs' -not -path '*/tests/*' -not -path '*/target/*' | sort)
mapfile -t css < <(find "${roots[@]}" -name '*.css' -not -path '*/target/*' | sort)

failed=0

# check KIND PATTERN MESSAGE: KIND is rust, css or all. Tests at the end of a
# Rust file (`#[cfg(test)]`) and comment lines do not count.
check() {
  local files=()
  case "$1" in
    rust) files=("${rust[@]}") ;;
    css) files=("${css[@]}") ;;
    all) files=("${rust[@]}" "${css[@]}") ;;
  esac
  [ ${#files[@]} -gt 0 ] || return 0
  local found
  found=$(PATTERN="$2" awk '
    FNR == 1 { tests = 0; before = "" }
    /^#\[cfg\(test\)\]/ { tests = 1 }
    {
      excused = $0 ~ /hig: ./ || before ~ /hig: ./
      comment = $0 ~ /^[ \t]*(\/\/|\/\*|\*)/
      if (!tests && !comment && !excused && $0 ~ ENVIRON["PATTERN"]) print FILENAME ":" FNR ": " $0
      before = comment ? $0 : ""
    }' "${files[@]}")
  if [ -n "$found" ]; then
    printf '%s\n%s\n\n' "$3" "$found"
    failed=1
  fi
}

check all '#[0-9a-fA-F]{6}([0-9a-fA-F]{2})?([^0-9a-zA-Z_]|$)|:[^:;]*#[0-9a-fA-F]{3,4}[ ;}"]' \
  'Literal colours: use a libadwaita variable (--accent-bg-color, --card-bg-color, ...).'
check all '(^|[^a-z_])(rgba?|hsla?|hwb|oklch|oklab)\([ 0-9.]+' \
  'Literal colours: use a libadwaita variable; mix with alpha() or color-mix().'
check all '(^|[^-a-z])(color|background|background-color|border|border-color|outline-color|fill|stroke|caret-color) *: *[^;]*(white|black|red|green|blue|yellow|orange|purple|gr[ae]y)( |;|})' \
  'Named colours: use a libadwaita variable.'
check rust 'RGBA::(new|parse|BLACK|WHITE|RED|GREEN|BLUE)' \
  'Literal colours in code: look the colour up in the widget (Widget::color) or the style manager.'
check rust 'gtk::(MessageDialog|Dialog|AboutDialog|ShortcutsWindow|AlertDialog|FileChooser[A-Za-z]*|Spinner|InfoBar|Statusbar|Assistant)([^A-Za-z]|$)' \
  'Old widgets: AdwDialog, AdwAlertDialog (Question), AdwAboutDialog, AdwShortcutsDialog, GtkFileDialog, AdwSpinner, AdwBanner.'
check rust '(gtk|adw)::(Window|ApplicationWindow|PreferencesWindow|AboutWindow|MessageDialog)::(new|builder)' \
  'More top-level windows: the app has one; use an AdwDialog.'
check rust 'adw::ToastOverlay::' 'A toast overlay of its own: send AppMsg::Toast (cx.toast).'
check rust '\.present\(Some\(|AlertDialog::(new|builder)' \
  'A dialog the hotkeys do not know: show it with cx.dialogs.present or cx.dialogs.ask.'
check rust '(struct|enum) (Toast|Spinner|Dialog|Modal|Popup)[A-Za-z]* *[{(]' \
  'An own toast, spinner or dialog: libadwaita has them.'
check css '\.(toast|spinner|dialog|modal|popup)[-a-z]* *[{,]' \
  'An own toast, spinner or dialog: libadwaita has them.'
check all 'dim-label' 'An old style class: libadwaita calls it "dimmed" now.'
check rust 'Lucide|lucide-' 'A Lucide icon: name it in icons.rs, with the reason, if neither Adwaita nor the icon library has it.'
check css '(^|[^-a-z])font-family *: *[^v]|font-size *: *[0-9.]+px' \
  'Own fonts: the system interface and monospace fonts, sizes in pt, em or rem.'

# An icon button needs a tooltip in the same statement or within the next
# lines. icon_button() and action_button() of cerbo-ui bring one.
icons=$(awk '
  function done() { if (open && !tip) print where; open = 0 }
  FNR == 1 { done(); tests = 0; before = "" }
  /^#\[cfg\(test\)\]/ { done(); tests = 1 }
  {
    comment = $0 ~ /^[ \t]*\/\//
    if (open && (FNR > last)) done()
    if (!tests && !comment && $0 ~ /(Toggle)?Button::(from_icon_name\(|builder\(\))|MenuButton::builder\(\)/) {
      done(); chain = 1; icon = ($0 ~ /from_icon_name/); tip = 0
      excused = $0 ~ /hig: ./ || before ~ /hig: ./
      start = FILENAME ":" FNR ": " $0; line = FNR
    }
    if (chain) {
      if ($0 ~ /icon_name\(/) icon = 1
      if ($0 ~ /\.label\(|hig: ./) excused = 1
      if ($0 ~ /tooltip/) tip = 1
      if ($0 ~ /;[ \t]*$/ || FNR > line + 25) {
        chain = 0
        if (icon && !tip && !excused) { open = 1; where = start; last = FNR + 4 }
      }
    } else if (open && $0 ~ /tooltip/) tip = 1
    before = comment ? $0 : ""
  }
  END { done() }' "${rust[@]}")
if [ -n "$icons" ]; then
  printf 'Icon buttons without a tooltip: use widgets::icon_button or widgets::action_button.\n%s\n\n' "$icons"
  failed=1
fi

[ "$failed" -eq 0 ] && echo "hig-check: nothing found in ${#rust[@]} Rust and ${#css[@]} CSS files"
exit "$failed"
