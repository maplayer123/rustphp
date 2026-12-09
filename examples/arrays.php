<?php
$users = ["Alex", "Max", "John"];
echo "Users: ", count($users), PHP_EOL;

$users[] = "David";
$users[1] = "Maxim";

foreach ($users as $user) {
    echo "- ", $user, PHP_EOL;
}