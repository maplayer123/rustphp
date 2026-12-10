<?php
function home() {
    echo "<h1>RustPHP Flight-style demo</h1>";
    echo "<p>This route is handled by get() and dispatch().</p>";
    echo "<form method=\"post\" action=\"/hello\">";
    echo "<input name=\"name\" placeholder=\"Your name\">";
    echo "<button>Say hello</button></form>";
}
function hello() {
    $name = $_POST["name"];
    if ($name == null || $name == "") {
        $name = "visitor";
    }
    echo "<h1>Hello, " . htmlspecialchars($name) . "!</h1>";
    echo "<p><a href=\"/\">Back</a></p>";
}
get("/", "home");
post("/hello", "hello");
dispatch();
?>
