const colors = require("tailwindcss/colors");

module.exports = {
  content: ["./templates/**/*.html"],
  theme: {
    extend: {
      fontFamily: {
        sans: ["Nunito", "ui-sans-serif", "system-ui", "sans-serif"],
        hand: ["Patrick Hand", "Nunito", "ui-sans-serif", "sans-serif"],
        script: ["Caveat", "Patrick Hand", "cursive"],
        note: ["Kalam", "Patrick Hand", "cursive"],
      },
      colors: {
        gray: colors.stone,
        ink: {
          DEFAULT: "#2a2a2a",
          soft: "#4a4a4a",
          muted: "#77736b",
        },
        paper: {
          DEFAULT: "#fffdf6",
          desk: "#efe8da",
          line: "#e6eef8",
          margin: "#f2a6a6",
          edge: "#e8e1d3",
        },
        pen: {
          blue: "#3e6fb0",
          red: "#c8553d",
        },
        tape: {
          yellow: "#f7d774",
          blue: "#a9d3e8",
          pink: "#f4b6b6",
          green: "#b9e0a5",
        },
        brand: {
          25: "#f4f8fc",
          50: "#edf3fa",
          100: "#dce7f4",
          200: "#bbd0ea",
          300: "#92b3dc",
          400: "#6690c9",
          500: "#3e6fb0",
          600: "#335c95",
          700: "#2a4b7a",
          800: "#223d63",
          900: "#1c3150",
          950: "#111e31",
        },
        success: {
          50: "#eef7ea",
          100: "#d9eed0",
          500: "#4f9a3a",
          600: "#3f7f2e",
          700: "#326526",
        },
        error: {
          50: "#fbefec",
          100: "#f6dad3",
          500: "#c8553d",
          600: "#b04630",
          700: "#8f3826",
        },
        warning: {
          50: "#fdf6e3",
          100: "#faeab8",
          500: "#d99a1e",
          600: "#b97e12",
          700: "#93630e",
        },
      },
      boxShadow: {
        "theme-sm": "0 1px 2px rgba(60, 45, 20, 0.08), 0 1px 1px rgba(60, 45, 20, 0.05)",
        "theme-md": "0 14px 26px -14px rgba(0, 0, 0, 0.35)",
        "focus-ring": "0 0 0 4px rgba(62, 111, 176, 0.15)",
        paper: "0 14px 26px -14px rgba(0, 0, 0, 0.35)",
      },
      borderRadius: {
        sketch: "255px 15px 225px 15px / 15px 225px 15px 255px",
      },
    },
  },
  plugins: [require("@tailwindcss/forms")],
};
