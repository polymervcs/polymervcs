mkdir -p ./gui/assets/allo-font/fonts/webfonts
cp ./node_modules/allo-font/allo.css ./node_modules/allo-font/OFL.txt ./gui/assets/allo-font/
cp ./node_modules/allo-font/fonts/webfonts/AlloVariable.woff2 ./node_modules/allo-font/fonts/webfonts/Allo-*Oblique.woff2 ./gui/assets/allo-font/fonts/webfonts/
npx @tailwindcss/cli -i ./input.css -o ./gui/assets/tailwind.css --watch
