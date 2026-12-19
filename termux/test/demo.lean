import Mathlib

#check Real.sin_sq_add_cos_sq

example (x y : ℝ) : (x + y) ^ 2 = x ^ 2 + 2 * x * y + y ^ 2 := by ring

#eval (List.range 10).sum
