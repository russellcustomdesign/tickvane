// Tickvane mark (logo variant 2: tick price line ending in an arrow).
export function LogoMark({ size = 28 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 100 100" role="img" aria-label="Tickvane">
      <rect x="0" y="0" width="100" height="100" rx="22" fill="#0F1620" />
      <g transform="translate(8 8) scale(0.84)">
        <polyline points="12,72 24,62 32,68 42,52 50,58 60,44 64,48 72,34" fill="none" stroke="#2EBD85" strokeWidth="7" strokeLinejoin="round" strokeLinecap="round" />
        <polygon points="83.5,20 78.2,39.1 65.8,28.9" fill="#2EBD85" />
        <circle cx="24" cy="62" r="3" fill="#E6EDF5" />
        <circle cx="42" cy="52" r="3" fill="#E6EDF5" />
        <circle cx="60" cy="44" r="3" fill="#E6EDF5" />
      </g>
    </svg>
  );
}
