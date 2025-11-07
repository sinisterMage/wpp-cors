-- wpp.config.hs
-- W++ CORS Library Configuration
-- Cross-Origin Resource Sharing header management

main :: IO ()
main = do
  entrypoint "src/main.wpp"
  package   "cors"
  version   "1.0.0"
  license   "MIT"
  author    "Ofek Bickel"
  description "CORS (Cross-Origin Resource Sharing) header management library for W++"
  repository "https://github.com/WPlusPlus/wpp-cors"
  keywords ["cors", "http", "headers", "web", "security"]
  println  "✨ CORS library configuration loaded"
