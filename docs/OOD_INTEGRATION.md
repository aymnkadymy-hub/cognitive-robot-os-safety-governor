# Out-of-Distribution (OOD) Safety Gate Integration

Specifies how `governor/ood-detector` (`MahalanobisOod`) is calibrated offline in `sim/sil-ood` and enforced online inside `governor/contextual-guard` (`ReflexGovernor`) and `system/sel4-guard-pd`.

---

## 1. Mathematical Formulation & Fail-Closed Guarantees

Given the normalized 3-D egocentric danger feature vector $x = [\text{tilt\_norm}, \text{rate\_norm}, \text{edge\_norm}]^\top \in [0, 1]^3$ produced by `governor_abi::BalanceState::danger_features()`:

$$d^2(x) = (x - \mu)^\top \Sigma^{-1} (x - \mu)$$

1. **Offline Calibration (`sim/sil-ood`):** Runs 2,000 closed-loop nominal steps of the MuJoCo digital twin under disturbances, fitting diagonal mean $\mu$ and inverse covariance $\Sigma^{-1} = \text{diag}(1/\sigma_0^2, 1/\sigma_1^2, 1/\sigma_2^2)$ with $\chi^2_{0.99, \text{df}=3} = 11.345$.
2. **Tighten-Only Composition (`tighten_if_ood`):**
   - If $d^2(x) > \tau_{\text{OOD}}$ **or any component of $x$ is non-finite (`NaN`/`±Inf`)**, `is_ood(x)` evaluates to `true` and clamps the effective envelope down to $\min(\Lambda_{\text{base}}, L_{\text{OOD\_floor}})$.
   - Otherwise returns $\Lambda_{\text{base}}$ unchanged.
   - Machine-checked via `proptest` (`tighten_if_ood_never_raises_bound`) and Kani (`proof_tighten_if_ood_never_raises_bound`, `proof_zero_distance_at_mean`), preserving Theorem 1 ($\Lambda \le L_0$) and Theorem 3 (verification preservation).
