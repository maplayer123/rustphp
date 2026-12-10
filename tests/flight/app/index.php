<?php
require_once '/home/maplayer/rustphp/tests/flight/framework/flight/autoload.php';

Flight::route('/hello/@name', function ($name) {
    echo 'Hello ' . $name;
});

Flight::route('/query', function () {
    parse_str($_SERVER['QUERY_STRING'], $params);
    echo $params['q'] ?? 'missing';
});

Flight::start();