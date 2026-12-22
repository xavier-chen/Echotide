// {"name":"网页搜索","trigger":"搜索","about":"用默认浏览器搜索内容","permissions":["open","answer"]}
if arg == "" { [answer("试试「搜索 Rust 教程」")] }
else { [open_url("https://www.bing.com/search?q=" + encode(arg))] }
