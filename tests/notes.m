#import <UIKit/UIKit.h>
#import <SQLiteKit/SQLiteKit.h>
#import <AgentGraph/AgentGraph.h>

@interface AppDelegate : UIResponder <UIApplicationDelegate>
@property(strong, nonatomic) UIWindow *window;
@end

@implementation AppDelegate
- (BOOL)application:(UIApplication *)app didFinishLaunchingWithOptions:(NSDictionary *)options {
    if (![AGMemoryStateStore new]) return NO;
    NSError *error = nil;
    NSURL *dir = [NSFileManager.defaultManager URLForDirectory:NSApplicationSupportDirectory
        inDomain:NSUserDomainMask appropriateForURL:nil create:YES error:&error];
    SQLiteConnection *db = [[SQLiteConnection alloc] initWithPath:
        [dir URLByAppendingPathComponent:@"notes.db"].path];
    if (![db execute:@"CREATE TABLE IF NOT EXISTS notes (body TEXT)" parameters:@[] error:&error]) return NO;
    DBKResult *result = [db execute:@"SELECT body FROM notes" parameters:@[] error:&error];
    if (!result) return NO;
    NSString *status = @"saved";
    if (result.rows.count) {
        status = [result.rows.firstObject stringForColumn:@"body"];
    } else if (![db execute:@"INSERT INTO notes VALUES (?)" parameters:@[@"reopened"] error:&error]) {
        return NO;
    }
    [db disconnect];
    [status writeToURL:[dir URLByAppendingPathComponent:@"status"] atomically:YES
        encoding:NSUTF8StringEncoding error:&error];
    self.window = [[UIWindow alloc] initWithFrame:UIScreen.mainScreen.bounds];
    self.window.rootViewController = [UIViewController new];
    [self.window makeKeyAndVisible];
    return YES;
}
@end

int main(int argc, char **argv) {
    @autoreleasepool {
        return UIApplicationMain(argc, argv, nil, NSStringFromClass(AppDelegate.class));
    }
}
