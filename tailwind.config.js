module.exports = {
  content: ["./templates/**/*.html"],
  theme: {
    extend: {
      fontFamily: {
        sans: ["Outfit", "Inter", "ui-sans-serif", "system-ui", "sans-serif"],
      },
      colors: {
        brand: {
          25: "#f2f7ff",
          50: "#ecf3ff",
          100: "#dde9ff",
          200: "#c2d6ff",
          300: "#9cb9ff",
          400: "#7592ff",
          500: "#465fff",
          600: "#3641f5",
          700: "#2a31d8",
          800: "#252dae",
          900: "#262e89",
          950: "#161950",
        },
        success: {
          50: "#ecfdf3",
          100: "#d1fadf",
          500: "#12b76a",
          600: "#039855",
          700: "#027a48",
        },
        error: {
          50: "#fef3f2",
          100: "#fee4e2",
          500: "#f04438",
          600: "#d92d20",
          700: "#b42318",
        },
        warning: {
          50: "#fffaeb",
          100: "#fef0c7",
          500: "#f79009",
          600: "#dc6803",
          700: "#b54708",
        },
      },
      boxShadow: {
        "theme-sm": "0px 1px 3px 0px rgba(16, 24, 40, 0.1), 0px 1px 2px 0px rgba(16, 24, 40, 0.06)",
        "theme-md": "0px 4px 8px -2px rgba(16, 24, 40, 0.1), 0px 2px 4px -2px rgba(16, 24, 40, 0.06)",
        "focus-ring": "0px 0px 0px 4px rgba(70, 95, 255, 0.12)",
      },
    },
  },
  plugins: [require("@tailwindcss/forms")],
};
