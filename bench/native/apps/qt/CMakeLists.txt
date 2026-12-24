cmake_minimum_required(VERSION 3.21)
project(MosaicBenchQt LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_INTERPROCEDURAL_OPTIMIZATION ON)
find_package(Qt6 6.4 REQUIRED COMPONENTS Quick QuickControls2)
qt_standard_project_setup()

function(add_program name)
    cmake_parse_arguments(PARSE_ARGV 1 arg "" "URI" "SOURCES")
    qt_add_executable(${name} main.cpp)
    qt_add_qml_module(${name}
        URI ${arg_URI}
        VERSION 1.0
        RESOURCE_PREFIX /qt/qml
        OUTPUT_DIRECTORY ${CMAKE_BINARY_DIR}/qml/${arg_URI}
        QML_FILES ${name}/Main.qml
        SOURCES ${arg_SOURCES})
    # The resources must not have the folder of the source in their names.
    target_compile_definitions(${name} PRIVATE MAIN_QML="qrc:/qt/qml/${arg_URI}/${name}/Main.qml")
    target_include_directories(${name} PRIVATE ${name})
    target_link_libraries(${name} PRIVATE Qt6::Quick Qt6::QuickControls2)
    set_target_properties(${name} PROPERTIES MACOSX_BUNDLE ON)
endfunction()

add_program(counter URI Counter)
add_program(todo URI Todo SOURCES todo/items.cpp todo/items.h)
add_program(rows URI Rows SOURCES rows/rows.cpp rows/rows.h)
