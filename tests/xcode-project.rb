# Test fixture only. The package manager never edits a user's pbxproj.
require 'xcodeproj'
include Xcodeproj::Project::Object

project = Xcodeproj::Project.new('Consumer.xcodeproj')
ios = ARGV.first == 'ios'
target = project.new_target(:application, 'Consumer', ios ? :ios : :osx, ios ? '15.4' : '15.0')
target.add_file_references([project.main_group.new_file('Sources/main.m')])
target.build_configurations.each do |config|
  config.build_settings.merge!(
    'PRODUCT_BUNDLE_IDENTIFIER' => 'org.example.objcpmtest',
    'GENERATE_INFOPLIST_FILE' => 'YES',
    'CLANG_ENABLE_OBJC_ARC' => 'YES',
    'LD_RUNPATH_SEARCH_PATHS' => ios ? '$(inherited) @executable_path/Frameworks' : '$(inherited) @executable_path/../Frameworks'
  )
  config.build_settings['TARGETED_DEVICE_FAMILY'] = '1' if ios
end

package = project.new(XCLocalSwiftPackageReference)
package.relative_path = '.objcpm'
project.root_object.package_references << package
product = project.new(XCSwiftPackageProductDependency)
product.package = package
product.product_name = 'ObjCPMDependencies'
target.package_product_dependencies << product
link = project.new(PBXBuildFile)
link.product_ref = product
target.frameworks_build_phase.files << link
project.save
