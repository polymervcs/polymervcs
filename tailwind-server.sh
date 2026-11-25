mkdir -p ./server/assets/allo-font/fonts/webfonts
cp ./node_modules/allo-font/allo.css ./node_modules/allo-font/OFL.txt ./server/assets/allo-font/
cp ./node_modules/allo-font/fonts/webfonts/AlloVariable.woff2 ./node_modules/allo-font/fonts/webfonts/Allo-*Oblique.woff2 ./server/assets/allo-font/fonts/webfonts/
npx @tailwindcss/cli -i ./input.css -o ./server/assets/tailwind.css --watch
