# Lean 4 + mathlib4 (Termux native) environment
export LEAN4_PREFIX="$HOME/lean4"
case ":$PATH:" in
  *":$LEAN4_PREFIX/bin:"*) ;;
  *) export PATH="$LEAN4_PREFIX/bin:$PATH" ;;
esac
