# CSS Variables Scope and Global Styling

## Issue overview
CSS variables are defined under `:root` inside a component-scoped `<style>` block. Depending on scoping, these may not apply globally, leading to inconsistent theming.

## Plan (medium-level)
1. Move global CSS variables to a global stylesheet or a layout-level global style block.
2. Keep component styles scoped, but read variables from the global theme layer.
3. Ensure dark/light variants are centralized and consistent across components.
4. Validate variable resolution in dev tools to confirm proper scope.
5. Keep the theme surface minimal and explicit to reduce drift.
